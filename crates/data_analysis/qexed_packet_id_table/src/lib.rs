//! 编译期生成的 Minecraft 协议包 ID 静态查询表。
//!
//! `build.rs` 在构建时读取 `data/<协议号>.json`（54 个协议，协议号 4–779，共 9312 个包条目），
//! 生成静态 slice 与查询函数；本 crate 运行时不解析 JSON，也不构造 `HashMap`。
//!
//! 典型用法（供 `qexed_packet` 按版本自动生成包定义）：
//!
//! ```
//! use qexed_packet_id_table::{Direction, Stage, packet_name_of_id, protocol_id_of_packet};
//!
//! let id = protocol_id_of_packet(
//!     779,
//!     Stage::Configuration,
//!     Direction::Clientbound,
//!     "minecraft:cookie_request",
//! );
//! assert_eq!(id, Some(0));
//! assert_eq!(
//!     packet_name_of_id(779, Stage::Configuration, Direction::Clientbound, 0),
//!     Some("minecraft:cookie_request")
//! );
//! ```
//!
//! 包 ID 类型为 `i32`，与 `qexed_packet::Packet::ID` 一致，可直接用于 `const ID: i32 = ...`。

include!(concat!(env!("OUT_DIR"), "/qexed_packet_id_table_generated.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_779_cookie_request_is_zero() {
        assert_eq!(
            protocol_id_of_packet(
                779,
                Stage::Configuration,
                Direction::Clientbound,
                "minecraft:cookie_request"
            ),
            Some(0)
        );
        assert_eq!(
            packet_name_of_id(779, Stage::Configuration, Direction::Clientbound, 0),
            Some("minecraft:cookie_request")
        );
        assert_eq!(
            protocol_id_of_packet_by_name(
                779,
                "configuration",
                "clientbound",
                "minecraft:cookie_request"
            ),
            Some(0)
        );
    }

    #[test]
    fn protocol_775_reverse_matches_forward() {
        let group = packets(775, Stage::Play, Direction::Clientbound);
        let first = group.first().expect("775 play/clientbound must not be empty");
        assert_eq!(
            protocol_id_of_packet(775, first.stage, first.direction, first.name),
            Some(first.protocol_id)
        );
        assert_eq!(
            packet_name_of_id(775, first.stage, first.direction, first.protocol_id),
            Some(first.name)
        );
        // 具体样例：775 的 play/clientbound 包 0 为 minecraft:bundle_delimiter。
        assert_eq!(
            packet_name_of_id(775, Stage::Play, Direction::Clientbound, 0),
            Some("minecraft:bundle_delimiter")
        );
        assert_eq!(
            protocol_id_of_packet(
                775,
                Stage::Play,
                Direction::Clientbound,
                "minecraft:bundle_delimiter"
            ),
            Some(0)
        );
    }

    #[test]
    fn protocol_47_has_no_configuration_but_has_play() {
        assert!(packets(47, Stage::Configuration, Direction::Clientbound).is_empty());
        assert!(packets(47, Stage::Configuration, Direction::Serverbound).is_empty());
        assert!(!packets(47, Stage::Play, Direction::Clientbound).is_empty());
        assert!(!packets(47, Stage::Play, Direction::Serverbound).is_empty());
        assert_eq!(
            protocol_id_of_packet(
                47,
                Stage::Configuration,
                Direction::Clientbound,
                "minecraft:disconnect"
            ),
            None
        );
        assert!(try_packets(99999, Stage::Play, Direction::Clientbound).is_none());
        assert!(packets(99999, Stage::Play, Direction::Clientbound).is_empty());
    }

    #[test]
    fn protocol_range_endpoints_are_queryable() {
        for protocol in [4, 779] {
            assert!(contains_protocol(protocol));
            assert!(game_version_of_protocol(protocol).is_some());
            assert!(!versions_of_protocol(protocol).is_empty());
            assert!(packets_of_protocol(protocol).is_some_and(|p| !p.is_empty()));
        }
        assert!(!contains_protocol(5_000));
        assert!(!all_protocols().is_empty());
    }

    #[test]
    fn reverse_mapping_is_self_consistent_over_whole_table() {
        let mut count = 0usize;
        for entry in all_packets() {
            assert!(entry.name.starts_with("minecraft:"));
            count += 1;
        }
        assert_eq!(count, 9312);

        // 逐协议、逐分组验证 name -> id -> name 与 id -> name -> id 双向自洽。
        for &(protocol, table) in PACKETS_BY_PROTOCOL {
            for entry in table {
                assert_eq!(
                    protocol_id_of_packet(
                        protocol,
                        entry.stage,
                        entry.direction,
                        entry.name
                    ),
                    Some(entry.protocol_id),
                    "{} protocol {} {:?} {:?}",
                    entry.name,
                    protocol,
                    entry.stage,
                    entry.direction
                );
                assert_eq!(
                    packet_name_of_id(
                        protocol,
                        entry.stage,
                        entry.direction,
                        entry.protocol_id
                    ),
                    Some(entry.name)
                );
            }
        }
    }

    #[test]
    fn stage_and_direction_names_round_trip() {
        for stage in Stage::ALL {
            assert_eq!(Stage::from_name(stage.as_str()), Some(*stage));
        }
        for direction in Direction::ALL {
            assert_eq!(Direction::from_name(direction.as_str()), Some(*direction));
        }
        assert_eq!(Stage::from_name("unknown"), None);
        assert_eq!(Direction::from_name("unknown"), None);
    }
}
