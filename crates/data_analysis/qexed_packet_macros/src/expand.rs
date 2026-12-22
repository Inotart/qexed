//! versioned! 的展开核心：区间裁剪、布局等价类、嵌套类型解析与代码生成。
//!
//! 两条互不干扰的路径：
//! - 传统声明（`pub A { .. }` / `pub packet Ping<Dir, Stage> { .. }`）：行为保持不变。
//! - 新式包声明（`#[packet(name = .., stage = .., direction = ..)] pub struct X { .. }`）：
//!   布局键 = (struct 标识, version, stage, direction)，方向参与布局；
//!   字段级三维收窄、同名字段槽位校验、组合覆盖互斥、恒不活跃字段告警、
//!   以及「声明了但 JSON 并集里查不到」的编译期报错。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use proc_macro2::{Span, TokenStream};
use quote::{quote, ToTokens};
use syn::spanned::Spanned;
use syn::{parse_quote, GenericArgument, Ident, PathArguments, Type, Visibility};

use crate::parse::{Decl, FieldDecl, NewPacketDecl, PacketDecl, TypeDecl, VersionedInput};
use crate::tables;

/// 记录此前宏调用中声明过的版本化类型名，用于诊断跨块引用。
static KNOWN_VERSIONED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// 新式包声明的组合覆盖表：(包名, stage, direction) -> 声明它的 struct 名。
/// 用于「两个 struct 不得覆盖同一个组合」的编译期互斥检查。
static DECLARED_COMBOS: Mutex<BTreeMap<(String, String, String), String>> =
    Mutex::new(BTreeMap::new());

struct TypeInfo {
    vis: Visibility,
    name: String,
    is_packet: bool,
    /// 顶层 `#[codec]`：为非 packet 版本化类型的每个布局生成 `PacketCodec`。
    codec: bool,
    direction: Option<String>,
    stage: Option<String>,
    fields: Vec<FieldDecl>,
    field_ranges: Vec<Vec<String>>,
    support: Vec<String>,
    classes: Vec<ClassDef>,
    class_at: BTreeMap<String, usize>,
    resolved: bool,
}

struct ClassDef {
    versions: Vec<String>,
    fields: Vec<(Ident, Type)>,
}

/// 新式包声明的展开期状态。
struct NewPacketInfo {
    vis: Visibility,
    /// struct 标识（Rust 类型名）。
    name: String,
    /// 完整包名，如 `minecraft:keep_alive`。
    packet_name: String,
    fields: Vec<FieldDecl>,
    field_ranges: Vec<Vec<String>>,
    /// struct 声明的每个 (stage, direction) 组合 -> 该组合真实存在的版本。
    combos: Vec<((String, String), Vec<String>)>,
    /// 布局等价类。
    classes: Vec<Vec<(Ident, Type)>>,
    /// (version, stage, direction) -> 等价类下标。
    class_at: BTreeMap<(String, String, String), usize>,
}

pub fn expand(input: VersionedInput) -> TokenStream {
    let mut errors: Vec<syn::Error> = Vec::new();
    let mut plain: Vec<TokenStream> = Vec::new();
    let mut types: BTreeMap<String, TypeInfo> = BTreeMap::new();
    let mut packets: Vec<NewPacketInfo> = Vec::new();

    for decl in input.items {
        match decl {
            Decl::Plain(item) => plain.push(quote!(#item)),
            Decl::CodecPlain(item) => plain.push(generate_plain_codec(&item)),
            Decl::Versioned(TypeDecl {
                vis,
                name,
                fields,
                codec,
            }) => {
                let n = name.to_string();
                if types.contains_key(&n) {
                    errors.push(syn::Error::new(name.span(), format!("duplicate versioned type `{}`", n)));
                    continue;
                }
                types.insert(
                    n,
                    TypeInfo {
                        vis,
                        name: name.to_string(),
                        is_packet: false,
                        codec,
                        direction: None,
                        stage: None,
                        fields,
                        field_ranges: Vec::new(),
                        support: Vec::new(),
                        classes: Vec::new(),
                        class_at: BTreeMap::new(),
                        resolved: false,
                    },
                );
            }
            Decl::LegacyPacket(PacketDecl {
                vis,
                name,
                direction,
                stage,
                fields,
            }) => {
                let n = name.to_string();
                if types.contains_key(&n) {
                    errors.push(syn::Error::new(name.span(), format!("duplicate versioned type `{}`", n)));
                    continue;
                }
                let dir = normalize_direction(&direction);
                let st = normalize_stage(&stage);
                if dir.is_none() {
                    errors.push(syn::Error::new(
                        direction.span(),
                        "direction must be Clientbound/Serverbound (or Client/Server)",
                    ));
                }
                if st.is_none() {
                    errors.push(syn::Error::new(
                        stage.span(),
                        "stage must be Handshake/Status/Login/Configuration/Play",
                    ));
                }
                types.insert(
                    n,
                    TypeInfo {
                        vis,
                        name: name.to_string(),
                        is_packet: true,
                        codec: true,
                        direction: dir,
                        stage: st,
                        fields,
                        field_ranges: Vec::new(),
                        support: Vec::new(),
                        classes: Vec::new(),
                        class_at: BTreeMap::new(),
                        resolved: false,
                    },
                );
            }
            Decl::Packet(decl) => {
                if types.contains_key(&decl.name.to_string()) {
                    errors.push(syn::Error::new(
                        decl.name.span(),
                        format!("duplicate versioned type `{}`", decl.name),
                    ));
                    continue;
                }
                match build_new_packet(decl, &mut errors) {
                    Some(info) => packets.push(info),
                    None => {}
                }
            }
        }
    }

    // 字段区间与类型支持范围。
    for info in types.values_mut() {
        let mut support = BTreeSet::new();
        for (_idx, field) in info.fields.iter().enumerate() {
            let range = match tables::range_versions(field.start.as_deref(), field.end.as_deref()) {
                Ok(v) => v,
                Err(e) => {
                    errors.push(syn::Error::new(
                        field.name.span(),
                        format!("field `{}` of `{}`: {}", field.name, info.name, e),
                    ));
                    Vec::new()
                }
            };
            for v in &range {
                support.insert(v.clone());
            }
            info.field_ranges.push(range);
        }
        info.support = support.into_iter().collect();
        if info.support.is_empty() {
            errors.push(syn::Error::new(
                Span::call_site(),
                format!("type `{}` has no available version", info.name),
            ));
        }
    }

    // 跨块引用诊断：先注册本块，再检查外部引用。
    {
        let mut known = KNOWN_VERSIONED.lock().unwrap();
        for name in types.keys() {
            known.insert(name.clone());
        }
        for p in &packets {
            known.insert(p.name.clone());
        }
        let current: BTreeSet<String> = types
            .keys()
            .cloned()
            .chain(packets.iter().map(|p| p.name.clone()))
            .collect();
        for info in types.values() {
            for field in &info.fields {
                let mut refs = Vec::new();
                collect_refs(&field.ty, &mut refs);
                for r in refs {
                    if !current.contains(&r) && known.contains(&r) {
                        errors.push(syn::Error::new(
                            field.ty.span(),
                            format!(
                                "cross-block reference to versioned type `{}` is not supported; \
                                 declare it in the same versioned! block",
                                r
                            ),
                        ));
                    }
                }
            }
        }
        // 新式包 struct 不能作为字段类型（布局键含 stage/direction，无法静态解析）。
        for p in &packets {
            for field in &p.fields {
                let mut refs = Vec::new();
                collect_refs(&field.ty, &mut refs);
                for r in refs {
                    if packets.iter().any(|q| q.name == r) {
                        errors.push(syn::Error::new(
                            field.ty.span(),
                            format!(
                                "packet struct `{}` cannot be used as a field type; \
                                 its layout depends on (version, stage, direction)",
                                r
                            ),
                        ));
                    }
                }
            }
        }
    }

    // 依赖图：循环引用检查 + 拓扑序。
    let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (name, info) in &types {
        let mut set = BTreeSet::new();
        for field in &info.fields {
            let mut refs = Vec::new();
            collect_refs(&field.ty, &mut refs);
            for r in refs {
                if types.contains_key(&r) {
                    set.insert(r);
                }
            }
        }
        deps.insert(name.clone(), set);
    }
    let mut color: BTreeMap<String, u8> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    for name in types.keys() {
        if color.get(name).copied().unwrap_or(0) == 0 {
            dfs(name, &deps, &mut color, &mut order, &mut errors);
        }
    }

    // 可用性传播：被引用的版本化类型在某版本不可用时，父类型在该版本也不可用。
    let mut changed = true;
    while changed {
        changed = false;
        let supports: BTreeMap<String, Vec<String>> = types
            .iter()
            .map(|(k, v)| (k.clone(), v.support.clone()))
            .collect();
        for (name, info) in types.iter_mut() {
            let ds = deps.get(name).cloned().unwrap_or_default();
            let mut keep = Vec::new();
            for v in &info.support {
                let ok = ds
                    .iter()
                    .all(|d| supports.get(d).is_some_and(|s| s.contains(v)));
                if ok {
                    keep.push(v.clone());
                } else {
                    changed = true;
                }
            }
            info.support = keep;
        }
    }

    // 数据包：去掉没有 ID 的版本；ID 歧义直接报错。
    for info in types.values_mut() {
        if !info.is_packet {
            continue;
        }
        let (Some(dir), Some(st)) = (info.direction.as_deref(), info.stage.as_deref()) else {
            continue;
        };
        let name = format!("minecraft:{}", snake(&info.name));
        let mut keep = Vec::new();
        for v in &info.support {
            // 该版本没有该包（例如早期协议无 configuration 阶段）时，直接排除该版本。
            if tables::packet_id(v, st, dir, &name).is_ok() {
                keep.push(v.clone());
            }
        }
        info.support = keep;
    }

    // 按拓扑序解析每个 (类型, 版本) 的字段并求布局等价类。
    for name in &order {
        let mut resolved_fields: BTreeMap<String, Vec<(String, Vec<(Ident, Type)>)>> =
            BTreeMap::new();
        let support = types.get(name).map(|t| t.support.clone()).unwrap_or_default();
        for version in &support {
            let info = types.get(name).expect("type must exist");
            let mut active: Vec<(String, usize, &FieldDecl)> = Vec::new();
            for (idx, field) in info.fields.iter().enumerate() {
                if info.field_ranges[idx].contains(version) {
                    active.push((field.name.to_string(), idx, field));
                }
            }
            // 字段槽：同名声明超过一个命中即冲突；同名多声明但在支持范围内零命中即缺口。
            let mut by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for (n, idx, _) in &active {
                by_name.entry(n.clone()).or_default().push(*idx);
            }
            let mut bad = false;
            for (n, ids) in &by_name {
                if ids.len() > 1 {
                    errors.push(syn::Error::new(
                        Span::call_site(),
                        format!(
                            "field slot `{}` of `{}` has {} active declarations at version {}",
                            n,
                            info.name,
                            ids.len(),
                            version
                        ),
                    ));
                    bad = true;
                }
            }
            let decl_counts: BTreeMap<String, usize> = {
                let mut m = BTreeMap::new();
                for f in &info.fields {
                    *m.entry(f.name.to_string()).or_insert(0) += 1;
                }
                m
            };
            for (n, count) in &decl_counts {
                if *count > 1 && !by_name.contains_key(n) {
                    errors.push(syn::Error::new(
                        Span::call_site(),
                        format!(
                            "field slot `{}` of `{}` has no active declaration at version {}",
                            n, info.name, version
                        ),
                    ));
                    bad = true;
                }
            }
            if bad {
                continue;
            }

            let ctx = Ctx { types: &types };
            let mut resolved = Vec::new();
            for (_n, _, field) in active {
                let ty = match resolve_type(&field.ty, &ctx, version) {
                    Ok(t) => t,
                    Err(e) => {
                        errors.push(syn::Error::new(field.ty.span(), e));
                        continue;
                    }
                };
                resolved.push((field.name.clone(), ty));
            }
            let mut sig = String::new();
            for (n, ty) in &resolved {
                sig.push_str(&format!("{}:{};", n, quote!(#ty).to_string()));
            }
            resolved_fields.entry(sig).or_default().push((version.clone(), resolved));
        }

        let mut classes = Vec::new();
        let mut class_at = BTreeMap::new();
        for (_, entries) in resolved_fields {
            let mut versions = Vec::new();
            let fields = entries
                .first()
                .map(|(_, f)| f.clone())
                .unwrap_or_default();
            for (v, _) in entries {
                versions.push(v.clone());
                class_at.insert(v, classes.len());
            }
            classes.push(ClassDef { versions, fields });
        }
        if let Some(info) = types.get_mut(name) {
            info.classes = classes;
            info.class_at = class_at;
            info.resolved = true;
        }
    }

    // 新式包：槽位校验 + 布局等价类。
    let ctx = Ctx { types: &types };
    let mut packet_out: Vec<TokenStream> = Vec::new();
    for info in packets.iter_mut() {
        match resolve_new_packet(info, &ctx, &mut errors) {
            Some(ts) => packet_out.push(ts),
            None => {}
        }
    }

    if !errors.is_empty() {
        let mut out = TokenStream::new();
        for e in errors {
            out.extend(e.to_compile_error());
        }
        return out;
    }

    let mut out = TokenStream::new();
    for p in plain {
        out.extend(p);
    }
    for info in types.values() {
        out.extend(generate_type(info));
    }
    for ts in packet_out {
        out.extend(ts);
    }
    out
}

/// 校验 struct 声明并建立展开期状态。
fn build_new_packet(decl: NewPacketDecl, errors: &mut Vec<syn::Error>) -> Option<NewPacketInfo> {
    let NewPacketDecl {
        vis,
        name,
        packet_name,
        packet_name_span,
        stages,
        directions,
        fields,
    } = decl;

    let mut norm_stages: Vec<String> = Vec::new();
    for id in &stages {
        match normalize_stage(id) {
            Some(s) => {
                if !norm_stages.contains(&s) {
                    norm_stages.push(s);
                }
            }
            None => errors.push(syn::Error::new(
                id.span(),
                "stage must be Handshake/Status/Login/Configuration/Play",
            )),
        }
    }
    let mut norm_dirs: Vec<String> = Vec::new();
    for id in &directions {
        match normalize_direction(id) {
            Some(d) => {
                if !norm_dirs.contains(&d) {
                    norm_dirs.push(d);
                }
            }
            None => errors.push(syn::Error::new(
                id.span(),
                "direction must be Clientbound/Serverbound (or Client/Server)",
            )),
        }
    }
    if norm_stages.is_empty() || norm_dirs.is_empty() {
        return None;
    }

    // 反向检查：声明了但 JSON 全部协议都查不到的组合必须报错。
    let mut combos: Vec<((String, String), Vec<String>)> = Vec::new();
    for s in &norm_stages {
        for d in &norm_dirs {
            if !tables::combo_in_union(&packet_name, s, d) {
                errors.push(syn::Error::new(
                    packet_name_span,
                    format!(
                        "packet `{}` declares combination ({}/{}) which does not exist in any of the \
                         packet id tables; check the packet name, stage and direction",
                        packet_name, s, d
                    ),
                ));
                continue;
            }
            let versions = tables::combo_versions(&packet_name, s, d)
                .into_iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>();
            if versions.is_empty() {
                errors.push(syn::Error::new(
                    packet_name_span,
                    format!(
                        "packet `{}` combination ({}/{}) has no actual version",
                        packet_name, s, d
                    ),
                ));
                continue;
            }
            combos.push(((s.clone(), d.clone()), versions));
        }
    }

    // 组合覆盖互斥：两个 struct 不得覆盖同一个 (name, stage, direction)。
    {
        let mut declared = DECLARED_COMBOS.lock().unwrap();
        for ((s, d), _) in &combos {
            let key = (packet_name.clone(), s.clone(), d.clone());
            if let Some(other) = declared.get(&key) {
                if *other != name.to_string() {
                    errors.push(syn::Error::new(
                        name.span(),
                        format!(
                            "packet combination `{}` ({}/{}) is already covered by struct `{}`; \
                             two structs must not cover the same combination",
                            packet_name, s, d, other
                        ),
                    ));
                }
            } else {
                declared.insert(key, name.to_string());
            }
        }
    }

    // 字段版本区间。
    let mut field_ranges: Vec<Vec<String>> = Vec::new();
    for field in &fields {
        match tables::range_versions(field.start.as_deref(), field.end.as_deref()) {
            Ok(v) => field_ranges.push(v),
            Err(e) => {
                errors.push(syn::Error::new(
                    field.name.span(),
                    format!("field `{}` of `{}`: {}", field.name, name, e),
                ));
                field_ranges.push(Vec::new());
            }
        }
    }

    // 字段级收窄不得突破 struct 声明的组合集：越界的 stage / direction 视为恒不活跃，
    // 在 resolve_new_packet 里统一产出 warning。
    Some(NewPacketInfo {
        vis,
        name: name.to_string(),
        packet_name,
        fields,
        field_ranges,
        combos,
        classes: Vec::new(),
        class_at: BTreeMap::new(),
    })
}

/// 字段声明在给定 (version, stage, direction) 下是否活跃。
fn field_active(
    info: &NewPacketInfo,
    idx: usize,
    version: &str,
    stage: &str,
    direction: &str,
) -> bool {
    let field = &info.fields[idx];
    if !info.field_ranges[idx].iter().any(|v| v == version) {
        return false;
    }
    if let Some(stages) = &field.stages {
        if !stages
            .iter()
            .any(|id| normalize_stage_loose(id).as_deref() == Some(stage))
        {
            return false;
        }
    }
    if let Some(dirs) = &field.directions {
        if !dirs
            .iter()
            .any(|id| normalize_direction_loose(id).as_deref() == Some(direction))
        {
            return false;
        }
    }
    true
}

/// 校验槽位、求布局等价类并生成代码。
fn resolve_new_packet(
    info: &mut NewPacketInfo,
    ctx: &Ctx<'_>,
    errors: &mut Vec<syn::Error>,
) -> Option<TokenStream> {
    // 同名字段的声明分组。
    let mut decls_by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, f) in info.fields.iter().enumerate() {
        decls_by_name.entry(f.name.to_string()).or_default().push(idx);
    }

    let mut never_active: Vec<usize> = Vec::new();
    let mut ever_active = vec![false; info.fields.len()];
    let mut class_at: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    let mut sig_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut classes: Vec<Vec<(Ident, Type)>> = Vec::new();
    let mut bad = false;

    for ((stage, direction), versions) in &info.combos {
        for version in versions {
            let mut active_by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for idx in 0..info.fields.len() {
                if field_active(info, idx, version, stage, direction) {
                    ever_active[idx] = true;
                    active_by_name
                        .entry(info.fields[idx].name.to_string())
                        .or_default()
                        .push(idx);
                }
            }
            // 槽位校验：同名多声明必须恰好命中一个。
            for (fname, decls) in &decls_by_name {
                if decls.len() < 2 {
                    continue;
                }
                let hits = active_by_name.get(fname).cloned().unwrap_or_default();
                if hits.is_empty() {
                    errors.push(syn::Error::new(
                        info.fields[decls[0]].name.span(),
                        format!(
                            "field slot `{}` of `{}` has no active declaration at version {} \
                             for combination ({}/{})",
                            fname, info.name, version, stage, direction
                        ),
                    ));
                    bad = true;
                } else if hits.len() > 1 {
                    let a = &info.fields[hits[0]];
                    let b = &info.fields[hits[1]];
                    let a_ty = &a.ty;
                    let b_ty = &b.ty;
                    errors.push(syn::Error::new(
                        a.name.span(),
                        format!(
                            "field slot `{}` of `{}` has {} active declarations at version {} \
                             for combination ({}/{}): declaration #{} (`{}`) conflicts with \
                             declaration #{} (`{}`)",
                            fname,
                            info.name,
                            hits.len(),
                            version,
                            stage,
                            direction,
                            a.index,
                            quote!(#a_ty),
                            b.index,
                            quote!(#b_ty)
                        ),
                    ));
                    bad = true;
                }
            }
            if bad {
                continue;
            }

            // 解析字段类型并求布局签名。
            let mut resolved: Vec<(Ident, Type)> = Vec::new();
            for idx in 0..info.fields.len() {
                if !field_active(info, idx, version, stage, direction) {
                    continue;
                }
                let field = &info.fields[idx];
                let ty = match resolve_type(&field.ty, ctx, version) {
                    Ok(t) => t,
                    Err(e) => {
                        errors.push(syn::Error::new(field.ty.span(), e));
                        bad = true;
                        continue;
                    }
                };
                resolved.push((field.name.clone(), ty));
            }
            let mut sig = String::new();
            for (n, ty) in &resolved {
                sig.push_str(&format!("{}:{};", n, quote!(#ty).to_string()));
            }
            let ci = match sig_index.get(&sig) {
                Some(i) => *i,
                None => {
                    let i = classes.len();
                    sig_index.insert(sig.clone(), i);
                    classes.push(resolved);
                    i
                }
            };
            class_at.insert((version.clone(), stage.clone(), direction.clone()), ci);
        }
    }

    for (idx, active) in ever_active.iter().enumerate() {
        if !*active {
            never_active.push(idx);
        }
    }

    if bad {
        return None;
    }

    info.classes = classes;
    info.class_at = class_at;

    Some(generate_new_packet(info, &never_active))
}

fn generate_new_packet(info: &NewPacketInfo, never_active: &[usize]) -> TokenStream {
    let name = Ident::new(&info.name, Span::call_site());
    let vis = &info.vis;
    let enum_name = Ident::new(&format!("{}Layout", info.name), Span::call_site());
    let fn_name = Ident::new(&format!("{}_layout", snake(&info.name)), Span::call_site());

    let mut out = TokenStream::new();

    for (i, fields) in info.classes.iter().enumerate() {
        let struct_name = Ident::new(&format!("{}Layout{}", info.name, i + 1), Span::call_site());
        let decls = fields.iter().map(|(fname, ty)| quote!(pub #fname: #ty));
        let members: Vec<TokenStream> = fields.iter().map(|(fname, _)| quote!(#fname)).collect();
        let codec_impl = codec_impl_tokens(&struct_name, &members);
        out.extend(quote! {
            #[derive(::core::fmt::Debug, ::core::clone::Clone, ::core::default::Default)]
            pub struct #struct_name { #(#decls),* }
            impl #struct_name {
                /// 该布局由 `#[packet]` 声明产生，字段已声明。
                pub const FIELDS_DECLARED: bool = true;
            }
            #codec_impl
            impl ::qexed_packet::Packet for #struct_name {}
        });
    }

    let variants: Vec<Ident> = (0..info.classes.len())
        .map(|i| Ident::new(&format!("V{}", i + 1), Span::call_site()))
        .collect();
    out.extend(quote! {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum #enum_name { #(#variants),* }
    });

    // 运行时判别：按 (version, stage, direction) 精确匹配。
    let mut arms: Vec<TokenStream> = Vec::new();
    for ((version, stage, direction), idx) in &info.class_at {
        let v = proc_macro2::Literal::string(version);
        let s = proc_macro2::Literal::string(stage);
        let d = proc_macro2::Literal::string(direction);
        let variant = &variants[*idx];
        arms.push(quote! {
            (#v, #s, #d) => Some(#enum_name::#variant),
        });
    }
    let normalize = normalize_snippet();
    out.extend(quote! {
        #vis fn #fn_name(version: &str, stage: &str, direction: &str) -> Option<#enum_name> {
            #normalize
            match (norm.as_str(), stage, direction) {
                #(#arms)*
                _ => None,
            }
        }
    });

    // 每版本 × 每组合的类型别名。
    for ((version, stage, direction), idx) in &info.class_at {
        let alias = Ident::new(
            &format!(
                "{}{}{}{}",
                info.name,
                version_suffix(version),
                tables::stage_pascal(stage),
                tables::direction_pascal(direction)
            ),
            Span::call_site(),
        );
        let concrete = Ident::new(&format!("{}Layout{}", info.name, idx + 1), Span::call_site());
        out.extend(quote! {
            #vis type #alias = #concrete;
        });
    }

    // 恒不活跃字段告警：不得静默丢弃。
    for idx in never_active {
        let field = &info.fields[*idx];
        let note = format!(
            "qexed_packet_macros: field `{}` (declaration #{}) of packet struct `{}` (`{}`) is \
             never active. The struct declares combinations [{}]; the field's own narrowing \
             (stage = {}, direction = {}, version = {}..{}) excludes it from every declared \
             combination, so the declaration is dropped from all generated layouts.",
            field.name,
            field.index,
            info.name,
            info.packet_name,
            info.combos
                .iter()
                .map(|((s, d), _)| format!("{}/{}", s, d))
                .collect::<Vec<_>>()
                .join(", "),
            field
                .stages
                .as_ref()
                .map(|v| v.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("+"))
                .unwrap_or_else(|| "<inherited>".to_string()),
            field
                .directions
                .as_ref()
                .map(|v| v.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("+"))
                .unwrap_or_else(|| "<inherited>".to_string()),
            field.start.clone().unwrap_or_else(|| "<min>".to_string()),
            field.end.clone().unwrap_or_else(|| "<max>".to_string()),
        );
        let warn_const = Ident::new(
            &format!(
                "QEXED_NEVER_ACTIVE_{}_{}_{}",
                snake(&info.name).to_uppercase(),
                snake(&field.name.to_string()).to_uppercase(),
                field.index
            ),
            Span::call_site(),
        );
        out.extend(quote! {
            #[deprecated(note = #note)]
            #[allow(non_upper_case_globals)]
            const #warn_const: () = ();
            // 注意：这里**不能**加 `allow(deprecated)`——那会把恒不活跃字段告警
            // 100% 抑制，导致字段被静默丢弃。必须让 deprecated lint 真实触发。
            #[allow(unused)]
            const _: () = { let _ = #warn_const; };
        });
    }

    let _ = name;
    out
}

struct Ctx<'a> {
    types: &'a BTreeMap<String, TypeInfo>,
}

fn normalize_direction(ident: &Ident) -> Option<String> {
    match ident.to_string().as_str() {
        "Clientbound" | "Client" => Some("clientbound".to_string()),
        "Serverbound" | "Server" => Some("serverbound".to_string()),
        _ => None,
    }
}

fn normalize_stage(ident: &Ident) -> Option<String> {
    match ident.to_string().as_str() {
        "Handshake" => Some("handshake".to_string()),
        "Status" => Some("status".to_string()),
        "Login" => Some("login".to_string()),
        "Configuration" => Some("configuration".to_string()),
        "Play" => Some("play".to_string()),
        _ => None,
    }
}

/// 字段级注解允许小写写法（`configuration` / `clientbound`）。
fn normalize_stage_loose(ident: &Ident) -> Option<String> {
    match ident.to_string().to_ascii_lowercase().as_str() {
        "handshake" => Some("handshake".to_string()),
        "status" => Some("status".to_string()),
        "login" => Some("login".to_string()),
        "configuration" => Some("configuration".to_string()),
        "play" => Some("play".to_string()),
        _ => None,
    }
}

fn normalize_direction_loose(ident: &Ident) -> Option<String> {
    match ident.to_string().to_ascii_lowercase().as_str() {
        "clientbound" | "client" => Some("clientbound".to_string()),
        "serverbound" | "server" => Some("serverbound".to_string()),
        _ => None,
    }
}

fn collect_refs(ty: &Type, out: &mut Vec<String>) {
    match ty {
        Type::Path(tp) => {
            if tp.qself.is_none() && tp.path.segments.len() == 1 {
                out.push(tp.path.segments[0].ident.to_string());
            }
            for seg in &tp.path.segments {
                if let PathArguments::AngleBracketed(args) = &seg.arguments {
                    for arg in &args.args {
                        if let GenericArgument::Type(t) = arg {
                            collect_refs(t, out);
                        }
                    }
                }
            }
        }
        Type::Reference(r) => collect_refs(&r.elem, out),
        Type::Array(a) => collect_refs(&a.elem, out),
        Type::Slice(s) => collect_refs(&s.elem, out),
        Type::Tuple(t) => {
            for e in &t.elems {
                collect_refs(e, out);
            }
        }
        Type::Paren(p) => collect_refs(&p.elem, out),
        Type::Group(g) => collect_refs(&g.elem, out),
        Type::Ptr(p) => collect_refs(&p.elem, out),
        _ => {}
    }
}

fn dfs(
    name: &str,
    deps: &BTreeMap<String, BTreeSet<String>>,
    color: &mut BTreeMap<String, u8>,
    order: &mut Vec<String>,
    errors: &mut Vec<syn::Error>,
) {
    color.insert(name.to_string(), 1);
    if let Some(ds) = deps.get(name) {
        for d in ds {
            match color.get(d).copied().unwrap_or(0) {
                0 => dfs(d, deps, color, order, errors),
                1 => errors.push(syn::Error::new(
                    Span::call_site(),
                    format!("circular reference involving versioned type `{}` -> `{}`", name, d),
                )),
                _ => {}
            }
        }
    }
    color.insert(name.to_string(), 2);
    order.push(name.to_string());
}

fn resolve_type(ty: &Type, ctx: &Ctx<'_>, version: &str) -> Result<Type, String> {
    match ty {
        Type::Path(tp) => {
            if tp.qself.is_none() && tp.path.segments.len() == 1 && tp.path.segments[0].arguments.is_empty() {
                let n = tp.path.segments[0].ident.to_string();
                if let Some(info) = ctx.types.get(&n) {
                    let idx = info.class_at.get(version).ok_or_else(|| {
                        format!(
                            "versioned type `{}` is not available at version {} (needed by a field)",
                            n, version
                        )
                    })?;
                    let ident = Ident::new(&format!("{}Layout{}", n, idx + 1), Span::call_site());
                    return Ok(parse_quote!(#ident));
                }
            }
            let mut new = tp.clone();
            for seg in &mut new.path.segments {
                if let PathArguments::AngleBracketed(args) = &mut seg.arguments {
                    for arg in &mut args.args {
                        if let GenericArgument::Type(t) = arg {
                            *t = resolve_type(t, ctx, version)?;
                        }
                    }
                }
            }
            Ok(Type::Path(new))
        }
        Type::Reference(r) => {
            let mut n = r.clone();
            n.elem = Box::new(resolve_type(&r.elem, ctx, version)?);
            Ok(Type::Reference(n))
        }
        Type::Array(a) => {
            let mut n = a.clone();
            n.elem = Box::new(resolve_type(&a.elem, ctx, version)?);
            Ok(Type::Array(n))
        }
        Type::Slice(s) => {
            let mut n = s.clone();
            n.elem = Box::new(resolve_type(&s.elem, ctx, version)?);
            Ok(Type::Slice(n))
        }
        Type::Tuple(t) => {
            let mut n = t.clone();
            for e in &mut n.elems {
                *e = resolve_type(e, ctx, version)?;
            }
            Ok(Type::Tuple(n))
        }
        Type::Paren(p) => {
            let mut n = p.clone();
            n.elem = Box::new(resolve_type(&p.elem, ctx, version)?);
            Ok(Type::Paren(n))
        }
        Type::Group(g) => {
            let mut n = g.clone();
            n.elem = Box::new(resolve_type(&g.elem, ctx, version)?);
            Ok(Type::Group(n))
        }
        Type::Ptr(p) => {
            let mut n = p.clone();
            n.elem = Box::new(resolve_type(&p.elem, ctx, version)?);
            Ok(Type::Ptr(n))
        }
        _ => Ok(ty.clone()),
    }
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

fn version_suffix(v: &str) -> String {
    v.split('.').collect::<Vec<_>>().join("_")
}

fn generate_type(info: &TypeInfo) -> TokenStream {
    let name = &info.name;
    let vis = &info.vis;
    let enum_name = Ident::new(&format!("{}Layout", name), Span::call_site());
    let fn_name = Ident::new(&format!("{}_layout", snake(name)), Span::call_site());

    let mut out = TokenStream::new();
    let emit_codec = info.is_packet || info.codec;
    for (i, class) in info.classes.iter().enumerate() {
        let struct_name = Ident::new(&format!("{}Layout{}", name, i + 1), Span::call_site());
        let fields = class.fields.iter().map(|(fname, ty)| quote!(pub #fname: #ty));
        if emit_codec {
            let members: Vec<TokenStream> =
                class.fields.iter().map(|(fname, _)| quote!(#fname)).collect();
            let codec_impl = codec_impl_tokens(&struct_name, &members);
            let packet_impl = if info.is_packet {
                quote!(impl ::qexed_packet::Packet for #struct_name {})
            } else {
                TokenStream::new()
            };
            out.extend(quote! {
                #[derive(::core::fmt::Debug, ::core::clone::Clone, ::core::default::Default)]
                pub struct #struct_name { #(#fields),* }
                #codec_impl
                #packet_impl
            });
        } else {
            out.extend(quote! {
                pub struct #struct_name { #(#fields),* }
            });
        }
    }

    let variants: Vec<Ident> = (0..info.classes.len())
        .map(|i| Ident::new(&format!("V{}", i + 1), Span::call_site()))
        .collect();
    out.extend(quote! {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum #enum_name { #(#variants),* }
    });

    let arms: Vec<TokenStream> = info
        .classes
        .iter()
        .enumerate()
        .map(|(i, class)| {
            let pats = class.versions.iter().map(|v| {
                let lit = proc_macro2::Literal::string(v);
                quote!(#lit)
            });
            let variant = &variants[i];
            quote!(#(#pats)|* => Some(#enum_name::#variant),)
        })
        .collect();
    let normalize = normalize_snippet();
    out.extend(quote! {
        #vis fn #fn_name(version: &str) -> Option<#enum_name> {
            #normalize
            match norm.as_str() {
                #(#arms)*
                _ => None,
            }
        }
    });

    for (version, idx) in &info.class_at {
        let alias = Ident::new(&format!("{}{}", name, version_suffix(version)), Span::call_site());
        let concrete = Ident::new(&format!("{}Layout{}", name, idx + 1), Span::call_site());
        out.extend(quote! {
            #vis type #alias = #concrete;
        });
    }

    if info.is_packet {
        let dir = info.direction.as_deref().unwrap_or("clientbound");
        let st = info.stage.as_deref().unwrap_or("play");
        let packet_name = format!("minecraft:{}", snake(name));
        let id_fn = Ident::new(&format!("{}_id", snake(name)), Span::call_site());
        let mut id_arms = Vec::new();
        for version in &info.support {
            let id = match tables::packet_id(version, st, dir, &packet_name) {
                Ok(i) => i,
                Err(e) => {
                    out.extend(syn::Error::new(Span::call_site(), e).to_compile_error());
                    continue;
                }
            };
            let const_name = Ident::new(
                &format!("{}_ID_{}", snake(name).to_uppercase(), version_suffix(version)),
                Span::call_site(),
            );
            out.extend(quote! {
                #vis const #const_name: i32 = #id;
            });
            let lit = proc_macro2::Literal::string(version);
            id_arms.push(quote!(#lit => Some(#id),));
        }
        out.extend(quote! {
            #vis fn #id_fn(version: &str) -> Option<i32> {
                #normalize
                match norm.as_str() {
                    #(#id_arms)*
                    _ => None,
                }
            }
        });
        let _ = dir;
        let _ = st;
        let _ = packet_name;
    }

    out
}

/// 为生成的结构体产出 `impl ::qexed_packet::PacketCodec`：按字段声明顺序逐字段委托。
///
/// `members` 为字段访问名（命名结构体为字段 ident，元组结构体为下标 token）。
fn codec_impl_tokens(name: &Ident, members: &[TokenStream]) -> TokenStream {
    let (ser_body, de_body) = if members.is_empty() {
        (quote!(let _ = writer;), quote!(let _ = reader;))
    } else {
        (
            quote!(#(::qexed_packet::PacketCodec::serialize(&self.#members, writer)?;)*),
            quote!(#(::qexed_packet::PacketCodec::deserialize(&mut self.#members, reader)?;)*),
        )
    };
    quote! {
        impl ::qexed_packet::PacketCodec for #name {
            fn serialize(
                &self,
                writer: &mut ::qexed_packet::PacketWriter<'_>,
            ) -> ::core::result::Result<(), ::qexed_packet::error::PacketError> {
                #ser_body
                ::core::result::Result::Ok(())
            }
            fn deserialize(
                &mut self,
                reader: &mut ::qexed_packet::PacketReader<'_>,
            ) -> ::core::result::Result<(), ::qexed_packet::error::PacketError> {
                #de_body
                ::core::result::Result::Ok(())
            }
        }
    }
}

/// 带顶层 `#[codec]` 的普通透传 struct：保留原定义，追加 derive + `PacketCodec`（不实现 `Packet`）。
fn generate_plain_codec(item: &syn::ItemStruct) -> TokenStream {
    let name = &item.ident;
    let members: Vec<TokenStream> = match &item.fields {
        syn::Fields::Named(named) => named
            .named
            .iter()
            .filter_map(|f| f.ident.as_ref())
            .map(|id| quote!(#id))
            .collect(),
        syn::Fields::Unnamed(unnamed) => (0..unnamed.unnamed.len())
            .map(|i| {
                let idx = syn::Index::from(i);
                quote!(#idx)
            })
            .collect(),
        syn::Fields::Unit => Vec::new(),
    };
    let codec_impl = codec_impl_tokens(name, &members);
    quote! {
        #[derive(::core::fmt::Debug, ::core::clone::Clone, ::core::default::Default)]
        #item
        #codec_impl
    }
}

/// 生成内联版本规范化代码（在返回 Option 的函数体内使用 `?`）。
fn normalize_snippet() -> TokenStream {
    quote! {
        let norm: String = {
            let t = version.trim().trim_start_matches(|c| c == 'v' || c == 'V');
            let mut parts = t.split(|c| c == '.' || c == '_');
            let a = parts.next()?.parse::<u32>().ok()?;
            let b = match parts.next() {
                Some(p) => p.parse::<u32>().ok()?,
                None => 0,
            };
            let c = match parts.next() {
                Some(p) => p.parse::<u32>().ok()?,
                None => 0,
            };
            if parts.next().is_some() {
                return None;
            }
            format!("{}.{}.{}", a, b, c)
        };
    }
}

// 保留未使用导入的显式说明，避免 lint 噪音。
#[allow(dead_code)]
fn _unused(_: &dyn ToTokens) {}
