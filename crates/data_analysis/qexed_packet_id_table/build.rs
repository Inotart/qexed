//! 编译期读取 data/<协议号>.json，生成静态包 ID 查询表到 $OUT_DIR。

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

const STAGES: &[&str] = &["handshake", "status", "login", "configuration", "play"];
const DIRECTIONS: &[&str] = &["clientbound", "serverbound"];

fn as_u32(v: &Value) -> Option<u32> {
    v.as_u64().and_then(|n| u32::try_from(n).ok())
}

fn as_i32(v: &Value) -> Option<i32> {
    v.as_u64().and_then(|n| i32::try_from(n).ok())
}

fn lit(s: &str) -> String {
    format!("{:?}", s)
}

fn rerun_if_changed(path: impl std::fmt::Display) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "cargo:rerun-if-changed={path}");
}

fn main() {
    rerun_if_changed("build.rs");
    rerun_if_changed("data");

    let manifest_dir = PathBuf::from(
        env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"),
    );
    let data_dir = manifest_dir.join("data");

    let mut paths: Vec<PathBuf> = fs::read_dir(&data_dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", data_dir.display(), e))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();

    assert!(!paths.is_empty(), "no JSON data files found in {}", data_dir.display());

    // 协议号 -> (game_version, versions, 每个 stage/direction 的包列表)
    let mut protocols: BTreeMap<u32, (String, Vec<String>, BTreeMap<(String, String), Vec<(String, i32)>>)> =
        BTreeMap::new();

    for path in &paths {
        rerun_if_changed(path.display());
        let text = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
        let json: Value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("invalid JSON {}: {}", path.display(), e));

        assert_eq!(
            json.get("schema_version").and_then(as_u32),
            Some(1),
            "{}: unsupported schema_version",
            path.display()
        );
        let protocol = json
            .get("protocol_id")
            .and_then(as_u32)
            .unwrap_or_else(|| panic!("{}: bad protocol_id", path.display()));
        let game_version = json
            .get("game_version")
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{}: bad game_version", path.display()))
            .to_string();
        let versions = json
            .get("versions")
            .and_then(Value::as_array)
            .unwrap_or_else(|| panic!("{}: bad versions", path.display()))
            .iter()
            .map(|v| {
                v.as_str()
                    .unwrap_or_else(|| panic!("{}: bad version entry", path.display()))
                    .to_string()
            })
            .collect::<Vec<_>>();

        let states = json
            .get("states")
            .and_then(Value::as_object)
            .unwrap_or_else(|| panic!("{}: bad states", path.display()));
        let mut groups = BTreeMap::new();
        for stage in STAGES {
            let directions = states
                .get(*stage)
                .and_then(Value::as_object)
                .unwrap_or_else(|| panic!("{}: missing states.{}", path.display(), stage));
            for direction in DIRECTIONS {
                let list = directions
                    .get(*direction)
                    .and_then(Value::as_array)
                    .unwrap_or_else(|| {
                        panic!("{}: missing states.{}.{}", path.display(), stage, direction)
                    });
                let mut packets = Vec::new();
                for item in list {
                    let name = item
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_else(|| panic!("{}: bad packet name", path.display()))
                        .to_string();
                    let id = item
                        .get("protocol_id")
                        .and_then(as_i32)
                        .unwrap_or_else(|| panic!("{}: bad packet id", path.display()));
                    if packets.iter().any(|(n, _): &(String, i32)| n == &name) {
                        panic!("{}: duplicate packet name {} in {}.{}", path.display(), name, stage, direction);
                    }
                    if packets.iter().any(|(_, i): &(String, i32)| *i == id) {
                        panic!("{}: duplicate packet id {} in {}.{}", path.display(), id, stage, direction);
                    }
                    packets.push((name, id));
                }
                groups.insert(((*stage).to_string(), (*direction).to_string()), packets);
            }
        }
        if protocols
            .insert(protocol, (game_version, versions, groups))
            .is_some()
        {
            panic!("{}: duplicate protocol_id {}", path.display(), protocol);
        }
    }

    // ---------- 生成 Rust 源码 ----------
    let mut out = String::new();
    out.push_str("// 由 build.rs 从 data/<protocol_id>.json 自动生成，请勿手工编辑。\n\n");
    out.push_str(TYPES);

    let all_protocols = protocols
        .keys()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    out.push_str(&format!(
        "pub static ALL_PROTOCOLS: &[u32] = &[{}];\n\n",
        all_protocols
    ));

    let meta = protocols
        .iter()
        .map(|(p, (g, v, _))| {
            format!(
                "({}, {}, &[{}])",
                p,
                lit(g),
                v.iter().map(|s| lit(s)).collect::<Vec<_>>().join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join(",\n    ");
    out.push_str(&format!(
        "pub static PROTOCOL_META: &[(u32, &'static str, &'static [&'static str])] = &[\n    {}\n];\n\n",
        meta
    ));

    // 每个协议一个扁平静态数组（按 stage -> direction -> JSON 原始顺序），
    // 每个分组另有一个静态数组；当前 Rust 不允许在 static 初始化器中切片 static，
    // 因此分组表直接引用自己的静态数组（全部为只读数据，零运行时构造）。
    let mut by_protocol = Vec::new();
    let mut by_group = Vec::new();
    for (protocol, (_, _, groups)) in &protocols {
        let array_name = format!("P_{}", protocol);
        let mut flat = Vec::new();
        for stage in STAGES {
            for direction in DIRECTIONS {
                let packets = &groups[&((*stage).to_string(), (*direction).to_string())];
                let entries = packets
                    .iter()
                    .map(|(name, id)| {
                        format!(
                            "PacketEntry {{ stage: Stage::{}, direction: Direction::{}, name: {}, protocol_id: {} }}",
                            stage_name(stage),
                            direction_name(direction),
                            lit(name),
                            id
                        )
                    })
                    .collect::<Vec<_>>();
                let group_name = format!(
                    "G_{}_{}_{}",
                    protocol,
                    stage.to_ascii_uppercase(),
                    direction.to_ascii_uppercase()
                );
                out.push_str(&format!(
                    "static {}: [PacketEntry; {}] = [{}];\n",
                    group_name,
                    entries.len(),
                    entries.join(", ")
                ));
                by_group.push(format!(
                    "({}, Stage::{}, Direction::{}, &{})",
                    protocol,
                    stage_name(stage),
                    direction_name(direction),
                    group_name
                ));
                flat.extend(entries);
            }
        }
        out.push_str(&format!(
            "static {}: [PacketEntry; {}] = [\n    {},\n];\n",
            array_name,
            flat.len(),
            flat.join(",\n    ")
        ));
        by_protocol.push(format!("({}, &{})", protocol, array_name));
    }
    out.push_str("\n");
    out.push_str(&format!(
        "pub static PACKETS_BY_PROTOCOL: &[(u32, &'static [PacketEntry])] = &[\n    {},\n];\n\n",
        by_protocol.join(",\n    ")
    ));
    out.push_str(&format!(
        "pub static PACKETS_BY_GROUP: &[(u32, Stage, Direction, &'static [PacketEntry])] = &[\n    {},\n];\n\n",
        by_group.join(",\n    ")
    ));
    out.push_str(LOGIC);

    let out_path = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR must be set"))
        .join("qexed_packet_id_table_generated.rs");
    fs::write(&out_path, out)
        .unwrap_or_else(|e| panic!("cannot write {}: {}", out_path.display(), e));
}

fn stage_name(stage: &str) -> &'static str {
    match stage {
        "handshake" => "Handshake",
        "status" => "Status",
        "login" => "Login",
        "configuration" => "Configuration",
        "play" => "Play",
        other => panic!("unknown stage: {}", other),
    }
}

fn direction_name(direction: &str) -> &'static str {
    match direction {
        "clientbound" => "Clientbound",
        "serverbound" => "Serverbound",
        other => panic!("unknown direction: {}", other),
    }
}

/// 类型定义与查询逻辑模板，由 build.rs 原样写入生成文件（数据来自 JSON，逻辑固定）。
const TYPES: &str = r#"
/// 协议阶段（struct 中的 stage 字段）。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
#[repr(u8)]
pub enum Stage {
    Handshake,
    Status,
    Login,
    Configuration,
    Play,
}

impl Stage {
    /// 全部阶段，按协议握手顺序排列。
    pub const ALL: &'static [Stage] = &[
        Stage::Handshake,
        Stage::Status,
        Stage::Login,
        Stage::Configuration,
        Stage::Play,
    ];

    /// JSON 中的小写名称，如 "configuration"。
    pub const fn as_str(self) -> &'static str {
        match self {
            Stage::Handshake => "handshake",
            Stage::Status => "status",
            Stage::Login => "login",
            Stage::Configuration => "configuration",
            Stage::Play => "play",
        }
    }

    /// 从 JSON 名称（或宏 token 转成的字符串）解析阶段。
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "handshake" => Some(Stage::Handshake),
            "status" => Some(Stage::Status),
            "login" => Some(Stage::Login),
            "configuration" => Some(Stage::Configuration),
            "play" => Some(Stage::Play),
            _ => None,
        }
    }
}

impl std::str::FromStr for Stage {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Stage::from_name(s).ok_or(())
    }
}

/// 包的方向。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
#[repr(u8)]
pub enum Direction {
    Clientbound,
    Serverbound,
}

impl Direction {
    /// 全部方向。
    pub const ALL: &'static [Direction] = &[Direction::Clientbound, Direction::Serverbound];

    /// JSON 中的小写名称，如 "clientbound"。
    pub const fn as_str(self) -> &'static str {
        match self {
            Direction::Clientbound => "clientbound",
            Direction::Serverbound => "serverbound",
        }
    }

    /// 从 JSON 名称解析方向。
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "clientbound" => Some(Direction::Clientbound),
            "serverbound" => Some(Direction::Serverbound),
            _ => None,
        }
    }
}

impl std::str::FromStr for Direction {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Direction::from_name(s).ok_or(())
    }
}

/// 一个包在指定协议 / 阶段 / 方向下的静态条目。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub struct PacketEntry {
    pub stage: Stage,
    pub direction: Direction,
    /// 完整资源名，如 "minecraft:cookie_request"。
    pub name: &'static str,
    /// 与 qexed_packet::Packet::ID 同类型的 i32 包 ID。
    pub protocol_id: i32,
}
"#;

const LOGIC: &str = r#"
/// 全部存在的协议号（升序、静态）。
pub fn all_protocols() -> &'static [u32] {
    ALL_PROTOCOLS
}

/// 该协议号是否存在数据表。
pub fn contains_protocol(protocol: u32) -> bool {
    ALL_PROTOCOLS.binary_search(&protocol).is_ok()
}

/// 协议号对应的游戏版本区间原字符串，如 "26.1-26.1.2"。
pub fn game_version_of_protocol(protocol: u32) -> Option<&'static str> {
    PROTOCOL_META
        .iter()
        .find(|(p, _, _)| *p == protocol)
        .map(|(_, g, _)| *g)
}

/// 协议号对应的具体游戏版本列表（可能为空 slice）。
pub fn versions_of_protocol(protocol: u32) -> &'static [&'static str] {
    PROTOCOL_META
        .iter()
        .find(|(p, _, _)| *p == protocol)
        .map(|(_, _, v)| *v)
        .unwrap_or(&[])
}

/// 按协议号取该版本完整包表（含 stage/direction），未知协议返回 None。
pub fn packets_of_protocol(protocol: u32) -> Option<&'static [PacketEntry]> {
    PACKETS_BY_PROTOCOL
        .iter()
        .find(|(p, _)| *p == protocol)
        .map(|(_, packets)| *packets)
}

/// 遍历全部 9312 个包条目。
pub fn all_packets() -> impl Iterator<Item = &'static PacketEntry> + 'static {
    PACKETS_BY_PROTOCOL.iter().flat_map(|(_, packets)| packets.iter())
}

/// 按 (协议号, stage, direction) 枚举包；未知协议或空表返回空 slice。
pub fn packets(protocol: u32, stage: Stage, direction: Direction) -> &'static [PacketEntry] {
    try_packets(protocol, stage, direction).unwrap_or(&[])
}

/// 与 packets 相同，但可区分"协议不存在"与"该分组为空表"。
pub fn try_packets(
    protocol: u32,
    stage: Stage,
    direction: Direction,
) -> Option<&'static [PacketEntry]> {
    PACKETS_BY_GROUP
        .iter()
        .find(|(p, s, d, _)| *p == protocol && *s == stage && *d == direction)
        .map(|(_, _, _, packets)| *packets)
}

/// 正向查询：(协议号, stage, direction, 包名) -> 包 ID。
pub fn protocol_id_of_packet(
    protocol: u32,
    stage: Stage,
    direction: Direction,
    name: &str,
) -> Option<i32> {
    packets(protocol, stage, direction)
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| entry.protocol_id)
}

/// 反向查询：(协议号, stage, direction, 包 ID) -> 包名。
pub fn packet_name_of_id(
    protocol: u32,
    stage: Stage,
    direction: Direction,
    id: i32,
) -> Option<&'static str> {
    packets(protocol, stage, direction)
        .iter()
        .find(|entry| entry.protocol_id == id)
        .map(|entry| entry.name)
}

/// 字符串版正向查询，便于宏把 token 转成字符串后直接调用。
pub fn protocol_id_of_packet_by_name(
    protocol: u32,
    stage: &str,
    direction: &str,
    name: &str,
) -> Option<i32> {
    let stage = Stage::from_name(stage)?;
    let direction = Direction::from_name(direction)?;
    protocol_id_of_packet(protocol, stage, direction, name)
}

/// 字符串版反向查询，便于宏把 token 转成字符串后直接调用。
pub fn packet_name_of_id_by_name(
    protocol: u32,
    stage: &str,
    direction: &str,
    id: i32,
) -> Option<&'static str> {
    let stage = Stage::from_name(stage)?;
    let direction = Direction::from_name(direction)?;
    packet_name_of_id(protocol, stage, direction, id)
}
"#;
