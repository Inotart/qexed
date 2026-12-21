//! app_config：代替手写 impl qexed_config::Config。
//!
//! 用法：
//! ```rust,ignore
//! #[qexed_config_macros::app_config("/", "log")]
//! #[qexed_config_macros::app_config(ROOT = "./cfg", PATH = "/", NAME = "log")]
//! ```
//!
//! 生成 `impl ::qexed_config::Config`（PATH/NAME/SECRETS，可选 ROOT，前导 `::` 强制解析到
//! extern prelude，调用方本地的同名模块/导入不会干扰）。
//!
//! ROOT 可手动覆盖：写了 `ROOT = "..."` 时生成 `const ROOT: Option<&'static str> = Some(...)`，
//! 未启用 `qexed_config` 的 `global-root` 特征也能直接调用 `load_file` / `save_file` 等无根方法；
//! 不写 ROOT 时沿用 trait 默认的 `None`（此时需要 `global-root` 全局根目录或改用 `*_at` 方法）。
//!
//! 结构体与字段的 doc 原样透传，不做注入；机密规则只来自 autodoc 标签
//! （`<Secret />` 字段级、`<Secrets>...</Secrets>` 结构体级），不接受 secrets 参数。

use proc_macro::TokenStream;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{LitStr, Token};

#[proc_macro_attribute]
pub fn app_config(args: TokenStream, input: TokenStream) -> TokenStream {
    let arg_tokens: proc_macro2::TokenStream = args.into();
    let item_tokens: proc_macro2::TokenStream = input.into();
    match expand(arg_tokens, item_tokens) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn expand(
    arg_tokens: proc_macro2::TokenStream,
    item_tokens: proc_macro2::TokenStream,
) -> syn::Result<proc_macro2::TokenStream> {
    let config_args = parse_args(arg_tokens)?;
    let item: syn::Item = syn::parse2(item_tokens)?;
    let item_struct = match &item {
        syn::Item::Struct(s) => s,
        _ => {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "app_config only works on structs",
            ));
        }
    };
    let name = &item_struct.ident;

    // ---- 从 autodoc 收集机密模式（<Secret /> 字段标签 + <Secrets> 嵌套/通配路径）----
    // 属性宏先于 Derive 执行：读 doc 里的标签生成 SECRETS，并保持 doc 原样透传。
    let mut new_attrs: Vec<syn::Attribute> = Vec::new();
    for attr in &item_struct.attrs {
        new_attrs.push(attr.clone());
    }
    let mut secrets: Vec<String> = Vec::new();
    for attr in &item_struct.attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        let text = attr_doc_text(attr);
        // <Secrets>：多行/逗号分隔的嵌套或通配模式，如 auth.password, servers.*.api_key
        if let Some(inner) = tag_inner(&text, "Secrets") {
            for part in inner.split([',', '\n']) {
                let pattern = part.trim();
                if !pattern.is_empty() && !secrets.iter().any(|s| s == pattern) {
                    secrets.push(pattern.to_string());
                }
            }
        }
    }
    // 字段级 <Secret />：裸字段名进模式表（serde rename 后的键名优先）。
    if let syn::Fields::Named(named) = &item_struct.fields {
        for field in named.named.iter() {
            let has_secret = field.attrs.iter().any(|attr| {
                attr.path().is_ident("doc") && tag_self_closing(&attr_doc_text(attr), "Secret")
            });
            if !has_secret {
                continue;
            }
            let rust_name = field.ident.as_ref().expect("named field").to_string();
            let key = serde_rename_of(field).unwrap_or(rust_name);
            if !secrets.iter().any(|s| s == &key) {
                secrets.push(key);
            }
        }
    }

    // ---- impl Config ----
    let path_lit = LitStr::new(&config_args.path, proc_macro2::Span::call_site());
    let name_lit = LitStr::new(&config_args.name, proc_macro2::Span::call_site());
    let secrets_lits = secrets.iter().map(|s| quote! { #s });
    // 未显式提供 ROOT 时不生成该常量，沿用 trait 默认值 None，
    // 保持与旧版 trait / global-root 用法的兼容。
    let root_const = config_args.root.as_ref().map(|root| {
        let root_lit = LitStr::new(root, proc_macro2::Span::call_site());
        quote! { const ROOT: Option<&'static str> = Some(#root_lit); }
    });

    // attrs 去重：new_attrs 已含原 attrs，避免 item_struct 再带一份重复项
    let mut item_struct = item_struct.clone();
    item_struct.attrs = new_attrs;
    Ok(quote! {
        #item_struct

        impl ::qexed_config::Config for #name {
            #root_const
            const PATH: &'static str = #path_lit;
            const NAME: &'static str = #name_lit;
            const SECRETS: &'static [&'static str] = &[#(#secrets_lits),*];
        }
    })
}

fn attr_doc_text(attr: &syn::Attribute) -> String {
    if let syn::Meta::NameValue(nv) = &attr.meta {
        if let syn::Expr::Lit(lit) = &nv.value {
            if let syn::Lit::Str(s) = &lit.lit {
                return s.value();
            }
        }
    }
    String::new()
}

/// 参数既支持位置形式 `app_config(PATH, NAME)`，也支持命名形式
/// `app_config(ROOT = "...", PATH = "...", NAME = "...")`，两者可混用。
struct RawArgs(Vec<RawArg>);

enum RawArg {
    Positional(String),
    Named(String, String),
}

impl Parse for RawArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut args = Vec::new();
        while !input.is_empty() {
            if input.peek(LitStr) {
                let lit: LitStr = input.parse()?;
                args.push(RawArg::Positional(lit.value()));
            } else if input.peek(syn::Ident) {
                let key: syn::Ident = input.parse()?;
                input.parse::<Token![=]>()?;
                let value: LitStr = input.parse()?;
                args.push(RawArg::Named(key.to_string(), value.value()));
            } else {
                return Err(input.error(
                    "expected string literal or KEY = \"value\" (PATH, NAME, ROOT)",
                ));
            }
            if input.is_empty() {
                break;
            }
            input.parse::<Token![,]>()?;
        }
        Ok(Self(args))
    }
}

struct ConfigArgs {
    root: Option<String>,
    path: String,
    name: String,
}

fn parse_args(tokens: proc_macro2::TokenStream) -> syn::Result<ConfigArgs> {
    let raw: RawArgs = syn::parse2(tokens)?;
    let mut positional: Vec<String> = Vec::new();
    let mut root: Option<String> = None;
    let mut path: Option<String> = None;
    let mut name: Option<String> = None;

    for arg in raw.0 {
        match arg {
            RawArg::Positional(value) => positional.push(value),
            RawArg::Named(key, value) => match key.as_str() {
                "ROOT" | "root" => set_once(&mut root, "ROOT", value)?,
                "PATH" | "path" => set_once(&mut path, "PATH", value)?,
                "NAME" | "name" => set_once(&mut name, "NAME", value)?,
                _ => {
                    return Err(syn::Error::new(
                        proc_macro2::Span::call_site(),
                        format!("app_config: unknown argument `{key}` (expected PATH, NAME, ROOT)"),
                    ));
                }
            },
        }
    }

    match positional.as_slice() {
        [] => {}
        [p] => set_once(&mut path, "PATH", p.clone())?,
        [p, n] => {
            set_once(&mut path, "PATH", p.clone())?;
            set_once(&mut name, "NAME", n.clone())?;
        }
        _ => {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "app_config(PATH, NAME): at most two positional string arguments",
            ));
        }
    }

    let path = path.ok_or_else(|| {
        syn::Error::new(
            proc_macro2::Span::call_site(),
            "app_config: missing PATH (e.g. app_config(\"/\", \"log\") or app_config(PATH = \"/\", NAME = \"log\"))",
        )
    })?;
    let name = name.ok_or_else(|| {
        syn::Error::new(
            proc_macro2::Span::call_site(),
            "app_config: missing NAME (e.g. app_config(\"/\", \"log\") or app_config(PATH = \"/\", NAME = \"log\"))",
        )
    })?;

    if let Some(ref root) = root {
        if root.trim().is_empty() {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "app_config: ROOT must not be empty",
            ));
        }
    }

    Ok(ConfigArgs { root, path, name })
}

fn set_once(slot: &mut Option<String>, key: &str, value: String) -> syn::Result<()> {
    if slot.is_some() {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            format!("app_config: duplicate `{key}` argument"),
        ));
    }
    *slot = Some(value);
    Ok(())
}

/// 取标签内文（<Tag>...</Tag>），跨行有效。
fn tag_inner(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(text[start..end].to_string())
}

/// 自闭合标签判定（<Secret /> 及常见变体）。
fn tag_self_closing(text: &str, tag: &str) -> bool {
    text.contains(&format!("<{tag} />")) || text.contains(&format!("<{tag}/>"))
}

/// 字段的 serde rename 键名（显式 rename 才认；rename_all 交给文档侧的 serde 对齐逻辑）。
fn serde_rename_of(field: &syn::Field) -> Option<String> {
    for attr in &field.attrs {
        if !attr.path().is_ident("serde") {
            continue;
        }
        if let Ok(nested) =
            attr.parse_args_with(Punctuated::<syn::Meta, Token![,]>::parse_terminated)
        {
            for meta in nested {
                if let syn::Meta::NameValue(nv) = meta {
                    if nv.path.is_ident("rename") {
                        if let syn::Expr::Lit(lit) = &nv.value {
                            if let syn::Lit::Str(s) = &lit.lit {
                                return Some(s.value());
                            }
                        }
                    }
                }
            }
        }
    }
    None
}
