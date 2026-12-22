//! 展开期查询表：版本规范化、区间展开、协议号与包 ID 查询。
//! 全部数据来自 build.rs 生成的静态表，不依赖任何普通 crate 的运行时函数。

include!(concat!(env!("OUT_DIR"), "/qexed_packet_macros_generated.rs"));

/// 与 qexed_version::normalize_version 等价：v 前缀、_/. 分隔、缺段补零。
pub fn normalize_version(s: &str) -> Option<String> {
    let (a, b, c, _) = parse_version(s)?;
    Some(format!("{}.{}.{}", a, b, c))
}

/// 返回 (major, minor, patch, 段数)。
pub fn parse_version(s: &str) -> Option<(u32, u32, u32, usize)> {
    let t = s.trim().trim_start_matches(|c| c == 'v' || c == 'V');
    if t.is_empty() {
        return None;
    }
    let mut parts = t.split(|c| c == '.' || c == '_');
    let a = parts.next()?.parse::<u32>().ok()?;
    let mut b = 0u32;
    let mut c = 0u32;
    let mut n = 1usize;
    if let Some(p) = parts.next() {
        b = p.parse::<u32>().ok()?;
        n = 2;
    }
    if let Some(p) = parts.next() {
        c = p.parse::<u32>().ok()?;
        n = 3;
    }
    if parts.next().is_some() {
        return None;
    }
    Some((a, b, c, n))
}

fn encode(t: (u32, u32, u32)) -> u64 {
    t.0 as u64 * 1_000_000_000 + t.1 as u64 * 1_000_000 + t.2 as u64
}

fn parse(s: &str) -> Option<((u32, u32, u32), usize)> {
    let (a, b, c, n) = parse_version(s)?;
    Some(((a, b, c), n))
}

/// 展开 [start, end] 闭区间内的真实版本（规范化 x.y.z）。
/// 语义与 qexed_version::versions_in_range 一致：粒度须一致、仅实际存在的版本、
/// 反序/混粒度报错；end="-1" 表示最新正式版（上界粒度跟随 start）。
/// 二段粒度时，返回对应 minor 下的全部实际 patch 版本，以便统一布局命名。
pub fn range_versions(start: Option<&str>, end: Option<&str>) -> Result<Vec<String>, String> {
    let (s_trip, s_gran) = match start {
        Some(s) => {
            let (t, g) = parse(s).ok_or_else(|| format!("invalid version start: {}", s))?;
            (t, g)
        }
        None => {
            let first = ALL_PATCH_VERSIONS.first().ok_or("empty version axis")?;
            let (t, _g) = parse(first).ok_or("bad first version")?;
            (t, 3)
        }
    };

    let (e_trip, e_gran) = match end {
        None => {
            let last = ALL_PATCH_VERSIONS.last().ok_or("empty version axis")?;
            let (t, _) = parse(last).ok_or("bad last version")?;
            (t, s_gran)
        }
        Some(e) if e.trim() == "-1" => {
            let (t, _) = parse(LATEST_RELEASE_VERSION).ok_or("bad latest version")?;
            // 上界始终是最新正式版（含其 patch）；二段粒度的比较只在 hi 处放宽 patch。
            (t, s_gran)
        }
        Some(e) => {
            let (t, g) = parse(e).ok_or_else(|| format!("invalid version end: {}", e))?;
            (t, g)
        }
    };

    if s_gran != e_gran {
        return Err(format!(
            "version range granularity mismatch: {} segments vs {} segments",
            s_gran, e_gran
        ));
    }
    if s_gran != 2 && s_gran != 3 {
        return Err(format!("unsupported version granularity: {}", s_gran));
    }
    // 二段粒度只按 (major, minor) 比较：上界 minor 下全部实际 patch 都应命中，
    // 反序也按 minor 判断；不能用 encode(patch=u32::MAX)，它会溢出到 minor/major 位。
    let lo = encode(s_trip);
    let hi = encode(e_trip);
    if s_gran == 2 {
        let lo_minor = (s_trip.0, s_trip.1);
        let hi_minor = (e_trip.0, e_trip.1);
        if lo_minor > hi_minor {
            return Err(format!(
                "version range is reversed: {}.{} > {}.{}",
                lo_minor.0, lo_minor.1, hi_minor.0, hi_minor.1
            ));
        }
    } else if lo > hi {
        return Err(format!("version range is reversed: {} > {}", s_trip.0, e_trip.0));
    }

    let mut out = Vec::new();
    for v in ALL_PATCH_VERSIONS {
        let (t, _) = parse(v).ok_or("bad axis version")?;
        let hit = if s_gran == 2 {
            (t.0, t.1) >= (s_trip.0, s_trip.1) && (t.0, t.1) <= (e_trip.0, e_trip.1)
        } else {
            let n = encode(t);
            n >= lo && n <= hi
        };
        if hit {
            out.push((*v).to_string());
        }
    }
    if out.is_empty() {
        return Err(format!(
            "version range has no actual version: {}..{}",
            start.unwrap_or("-"),
            end.unwrap_or("-")
        ));
    }
    Ok(out)
}

/// 规范化版本 -> 协议号。
pub fn protocol_of_version(norm: &str) -> Option<u32> {
    VERSION_PROTOCOL
        .iter()
        .find(|(v, _)| *v == norm)
        .map(|(_, p)| *p)
}

/// 查询包 ID；(版本, stage, direction, name) 必须唯一命中，否则报错。
pub fn packet_id(norm: &str, stage: &str, direction: &str, name: &str) -> Result<i32, String> {
    let protocol = protocol_of_version(norm)
        .ok_or_else(|| format!("no protocol for version {}", norm))?;
    let mut found: Vec<i32> = PACKET_IDS
        .iter()
        .filter(|(v, s, d, n, _)| *v == norm && *s == stage && *d == direction && *n == name)
        .map(|(_, _, _, _, id)| *id)
        .collect();
    found.sort();
    found.dedup();
    match found.len() {
        0 => Err(format!(
            "missing packet id for {} in protocol {} ({}/{})",
            name, protocol, stage, direction
        )),
        1 => Ok(found[0]),
        _ => Err(format!(
            "ambiguous packet id for {} in protocol {} ({}/{}): {:?}",
            name, protocol, stage, direction, found
        )),
    }
}

/// 无冒号包名补 minecraft: 前缀。
pub fn full_name(name: &str) -> String {
    if name.contains(':') {
        name.to_string()
    } else {
        format!("minecraft:{}", name)
    }
}

/// 全量并集：JSON 里出现过的 (name, stage, direction)。
pub fn union_combos() -> &'static [(&'static str, &'static str, &'static str)] {
    UNION_COMBOS
}

/// 某个 (name, stage, direction) 是否在全部 54 个协议的并集里。
pub fn combo_in_union(name: &str, stage: &str, direction: &str) -> bool {
    UNION_COMBOS
        .iter()
        .any(|(n, s, d)| *n == name && *s == stage && *d == direction)
}

/// 某个组合在哪些规范化版本里真实存在（升序、去重）。
pub fn combo_versions(name: &str, stage: &str, direction: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = PACKET_IDS
        .iter()
        .filter(|(_, s, d, n, _)| *s == stage && *d == direction && *n == name)
        .map(|(v, _, _, _, _)| *v)
        .collect();
    out.sort_by_key(|v| parse_version(v).map(|t| (t.0, t.1, t.2)).unwrap_or((0, 0, 0)));
    out.dedup();
    out
}

/// 某个组合按协议号排序的 (protocol, id) 列表。
pub fn combo_protocol_ids(name: &str, stage: &str, direction: &str) -> Vec<(u32, i32)> {
    let mut out: Vec<(u32, i32)> = PROTOCOL_PACKET_IDS
        .iter()
        .filter(|(n, s, d, _, _)| *n == name && *s == stage && *d == direction)
        .map(|(_, _, _, p, i)| (*p, *i))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// 包名去掉 `minecraft:` 前缀后的模块名；`/` 归一为 `_`。
pub fn module_of(name: &str) -> String {
    let base = name.split_once(':').map(|(_, r)| r).unwrap_or(name);
    base.replace('/', "_")
}

/// 模块名 -> PascalCase 类型名前缀。
pub fn pascal_of(module: &str) -> String {
    let mut out = String::new();
    for part in module.split('_') {
        let mut cs = part.chars();
        if let Some(c) = cs.next() {
            out.extend(c.to_uppercase());
            out.push_str(cs.as_str());
        }
    }
    out
}

/// 模块名 -> SCREAMING_SNAKE 常量名前缀。
pub fn screaming_of(module: &str) -> String {
    module.to_ascii_uppercase()
}

/// stage 小写名 -> PascalCase。
pub fn stage_pascal(stage: &str) -> &'static str {
    match stage {
        "handshake" => "Handshake",
        "status" => "Status",
        "login" => "Login",
        "configuration" => "Configuration",
        _ => "Play",
    }
}

/// direction 小写名 -> PascalCase。
pub fn direction_pascal(direction: &str) -> &'static str {
    match direction {
        "clientbound" => "Clientbound",
        _ => "Serverbound",
    }
}
