//! 阶段 1 类型化 OPAQUE 组合的精确字段往返与黄金字节断言。
//!
//! 权威依据：Wiki 26.3（协议 777）`Java Edition protocol/Packets`、md_data 4..775
//! 类型表达式、官方 26.4.1 字节码（779）。字段定义见 `src/net_md_generated.rs`。

use bytes::{Bytes, BytesMut};
use qexed_packet::net_types::VarInt;
use qexed_packet::{PacketCodec, PacketReader, PacketWriter};
use qexed_protocol::md_dynamic::MdValue;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn encode<T: PacketCodec>(v: &T) -> Vec<u8> {
    let mut buf = BytesMut::new();
    PacketWriter::new(&mut buf).serialize(v).unwrap();
    buf.to_vec()
}

fn decode<T: PacketCodec>(bytes: &[u8]) -> T {
    let mut cur = Bytes::copy_from_slice(bytes);
    let v = {
        let mut r = PacketReader::new(&mut cur);
        r.deserialize().unwrap()
    };
    assert_eq!(bytes::Buf::remaining(&cur), 0, "decoder must consume all bytes");
    v
}

#[test]
fn sound_26_3_typed_registry_holder_and_exact_bytes() {
    use qexed_protocol::packets::sound::Sound26_3_0PlayClientbound;
    let expected = hex("03040000001000000020fffffff83f8000003f000000000000000000002a");
    let d: Sound26_3_0PlayClientbound = decode(&expected);
    assert_eq!(d.sound.id, VarInt(3));
    assert!(d.sound.data.is_none());
    assert_eq!(*d.sound_category, VarInt(4));
    assert_eq!((d.x, d.y, d.z), (16, 32, -8));
    assert_eq!((d.volume, d.pitch, d.seed), (1.0, 0.5, 42));
    assert_eq!(encode(&d), expected);
}

#[test]
fn update_attributes_26_3_typed_property_and_exact_bytes() {
    use qexed_protocol::packets::update_attributes::UpdateAttributes26_3_0PlayClientbound;
    let expected = hex("0701023ff800000000000000");
    let d: UpdateAttributes26_3_0PlayClientbound = decode(&expected);
    assert_eq!(d.entity_id, VarInt(7));
    assert_eq!(d.properties.len(), 1);
    assert_eq!(d.properties[0].key, VarInt(2));
    assert_eq!(d.properties[0].value, 1.5);
    assert!(d.properties[0].modifiers.is_empty());
    assert_eq!(encode(&d), expected);
}

#[test]
fn container_set_content_and_slot_26_3_typed_exact_bytes() {
    use qexed_protocol::packets::container_set_content::ContainerSetContent26_3_0PlayClientbound;
    use qexed_protocol::packets::container_set_slot::ContainerSetSlot26_3_0PlayClientbound;
    let expected_c = hex("00090000");
    let d: ContainerSetContent26_3_0PlayClientbound = decode(&expected_c);
    assert_eq!((d.window_id.0, d.state_id.0), (0, 9));
    assert!(d.items.is_empty());
    assert_eq!(d.carried_item_v12.value.get("itemCount"), Some(&MdValue::Int(0)));
    assert_eq!(encode(&d), expected_c);

    let expected_s = hex("0005000300");
    let ds: ContainerSetSlot26_3_0PlayClientbound = decode(&expected_s);
    assert_eq!((ds.window_id.0, ds.state_id.0, ds.slot), (0, 5, 3));
    assert_eq!(ds.item.value.get("itemCount"), Some(&MdValue::Int(0)));
    assert_eq!(encode(&ds), expected_s);
}

#[test]
fn set_entity_data_26_3_typed_metadata_end_marker() {
    use qexed_protocol::packets::set_entity_data::SetEntityData26_3_0PlayClientbound;
    let expected = hex("2aff");
    let d: SetEntityData26_3_0PlayClientbound = decode(&expected);
    assert_eq!(d.entity_id, VarInt(42));
    assert_eq!(d.metadata.value, MdValue::List(vec![]));
    assert_eq!(encode(&d), expected);
}

#[test]
fn commands_26_3_typed_empty_node_array() {
    use qexed_protocol::packets::commands::CommandsPlayClientbound1_21_6PlayClientbound;
    let expected = hex("0000");
    let d: CommandsPlayClientbound1_21_6PlayClientbound = decode(&expected);
    assert!(d.nodes.is_empty());
    assert_eq!(d.root_index, VarInt(0));
    assert_eq!(encode(&d), expected);
}

#[test]
fn set_player_team_26_2_to_26_4_typed_remove() {
    use qexed_protocol::packets::set_player_team::SetPlayerTeam26_3_0PlayClientbound;
    let expected = hex("0372656401");
    let d: SetPlayerTeam26_3_0PlayClientbound = decode(&expected);
    assert_eq!(d.body.team, "red");
    assert_eq!(d.body.method, 1);
    assert_eq!(encode(&d), expected);
}

#[test]
fn recipe_book_update_recipes_player_info_26_3_typed_exact_bytes() {
    use qexed_protocol::packets::player_info_update::PlayerInfoUpdate26_3_0PlayClientbound;
    use qexed_protocol::packets::recipe_book_add::RecipeBookAdd26_3_0PlayClientbound;
    use qexed_protocol::packets::update_recipes::UpdateRecipes26_3_0PlayClientbound;

    let r: RecipeBookAdd26_3_0PlayClientbound = decode(&hex("0001"));
    assert!(r.replace);
    assert!(r.entries.is_empty());
    assert_eq!(encode(&r), hex("0001"));

    let u: UpdateRecipes26_3_0PlayClientbound = decode(&hex("0000"));
    assert!(u.recipes.is_empty() && u.stone_cutter_recipes.is_empty());
    assert_eq!(encode(&u), hex("0000"));

    let p: PlayerInfoUpdate26_3_0PlayClientbound = decode(&hex("0000"));
    assert_eq!(p.body_v7.action, 0);
    assert!(p.body_v7.data.is_empty());
    assert_eq!(encode(&p), hex("0000"));
}

#[test]
fn explode_26_3_typed_center_radius_and_empty_particles() {
    use qexed_protocol::packets::explode::Explode26_3_0PlayClientbound;
    let expected = hex("3ff000000000000040000000000000004008000000000000408000000000000500000300");
    let d: Explode26_3_0PlayClientbound = decode(&expected);
    assert_eq!((d.center.x, d.center.y, d.center.z), (1.0, 2.0, 3.0));
    assert_eq!((d.radius_v3, d.block_count), (4.0, 5));
    assert!(d.player_knockback.is_none());
    assert_eq!(d.sound.id, VarInt(3));
    assert_eq!(encode(&d), expected);
}

#[test]
fn player_chat_26_3_typed_body_fields() {
    use qexed_protocol::packets::player_chat::PlayerChat26_3_0PlayClientbound;
    let mut body = PlayerChat26_3_0PlayClientbound::default().body;
    body.global_index = VarInt(1);
    body.sender_uuid = uuid::Uuid::nil();
    body.index = VarInt(2);
    body.plain_message = "hi".to_string();
    body.timestamp = 10;
    body.salt = 20;
    body.filter_type = VarInt(0);
    let v = PlayerChat26_3_0PlayClientbound { body };
    let bytes = encode(&v);
    let d: PlayerChat26_3_0PlayClientbound = decode(&bytes);
    assert_eq!(d.body.global_index, VarInt(1));
    assert_eq!(d.body.sender_uuid, uuid::Uuid::nil());
    assert_eq!(d.body.plain_message, "hi");
    assert_eq!((d.body.timestamp, d.body.salt), (10, 20));
    assert_eq!(d.body.filter_type, VarInt(0));
    assert_eq!(encode(&d), bytes);
}
