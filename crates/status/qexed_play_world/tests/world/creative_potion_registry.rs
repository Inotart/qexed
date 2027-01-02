//! 26.4.1 创造模式「食物与饮品」药水组件与 Configuration 注册表线格式回归测试。
//!
//! 根因定位依据（`joined-26.4.1.jar`，javap -p -c）：
//! - `net.minecraft.resources.RegistryDataLoader.SYNCHRONIZED_REGISTRIES`：
//!   Configuration 阶段只同步 34 个动态注册表；`minecraft:item` /
//!   `minecraft:data_component_type` / `minecraft:potion` / `minecraft:creative_mode_tab`
//!   均为客户端内建静态注册表，客户端从内建 48 项 `PotionIds.<clinit>` 生成创造药水。
//! - `net.minecraft.core.component.DataComponents.<clinit>`：`POTION_CONTENTS` = 54
//!   （与 `mapping-26.4.json` 的 `data_component_type` 一致）。
//! - `net.minecraft.world.item.alchemy.PotionContents.STREAM_CODEC`：
//!   `Optional<Holder<Potion>>` + `Optional<Int>` + `List<MobEffectInstance>` + `Optional<String>`；
//!   `Potion.STREAM_CODEC = ByteBufCodecs.holderRegistry(Registries.POTION)`（0 起 VarInt ID）。
//!   `PotionContents.EMPTY` 线字节 `[0,0,0,0]` → `PotionItem#getName` 返回
//!   `item.minecraft.potion.effect.empty`（中文「不可合成的药水」）+ `effect.none`（「无效果」）。
//!
//! 本测试用自造 779 帧断言 Configuration 注册表、创造物品药水组件编码正确，
//! 且 `read_item_stack_with_components` 可从客户端入站 `set_creative_mode_slot` 帧还原药水组件。

use std::path::Path;

use qexed_play_world::brewing::{POTION_NAMES, potion_effects, potion_name, potion_registry_id};
use qexed_play_world::codec::{
    COMPONENT_POTION_CONTENTS, PACKET_CONTAINER_SET_CONTENT, PACKET_CONTAINER_SET_SLOT,
    POTION_CONTENTS_EMPTY, SERVERBOUND_SET_CREATIVE_MODE_SLOT,
    container_set_content_window_payload, container_set_slot_payload,
    decode_potion_contents, encode_potion_contents, read_item_stack_with_components,
    read_set_creative_mode_slot_payload, read_string, read_varint,
    write_item_stack_with_components, write_string, write_varint,
};
use qexed_play_world::{ItemStack, Registry};

const REGISTRIES_JSON: &str =
    include_str!("../../../qexed_configuration/data/779/registries.json");
const TAGS_JSON: &str = include_str!("../../../qexed_configuration/data/779/tags.json");

/// 服务端声明 `minecraft:core/26.4.1` 后，客户端仅接受 `entry_id`（bool=false）的 registry_data 帧。
fn registry_data_frame(registry_id: &str, entries: &serde_json::Value) -> Vec<u8> {
    let list = entries.as_array().expect("registry entries must be array");
    let mut out = Vec::new();
    write_string(&mut out, registry_id);
    write_varint(&mut out, list.len() as i32);
    for item in list {
        let pair = item.as_array().expect("entry pair");
        write_string(&mut out, pair[0].as_str().expect("entry_id"));
        out.push(0); // Optional<Tag> absent: 客户端从 minecraft:core 载入条目 NBT
    }
    out
}

fn decode_registry_data(payload: &[u8]) -> (String, Vec<String>) {
    let mut cursor = 0;
    let id = read_string(payload, &mut cursor).expect("registry id");
    let count = read_varint(payload, &mut cursor).expect("entry count");
    assert!(count >= 0);
    let mut entries = Vec::with_capacity(count as usize);
    for _ in 0..count {
        entries.push(read_string(payload, &mut cursor).expect("entry_id"));
        assert_eq!(payload[cursor], 0, "core pack 路径不携带 NBT");
        cursor += 1;
    }
    assert_eq!(cursor, payload.len(), "registry_data 帧无残留字节");
    (id, entries)
}

fn tags_frame(doc: &serde_json::Value) -> Vec<u8> {
    let groups = doc["registries"].as_object().expect("tags.registries");
    let mut out = Vec::new();
    write_varint(&mut out, groups.len() as i32);
    for (registry, tags) in groups {
        let list = tags.as_array().expect("tag list");
        write_string(&mut out, registry);
        write_varint(&mut out, list.len() as i32);
        for tag in list {
            let pair = tag.as_array().expect("tag pair");
            write_string(&mut out, pair[0].as_str().expect("tag name"));
            let ids = pair[1].as_array().expect("tag ids");
            write_varint(&mut out, ids.len() as i32);
            for id in ids {
                write_varint(&mut out, id.as_i64().expect("tag id") as i32);
            }
        }
    }
    out
}

fn decode_tags(payload: &[u8]) -> Vec<(String, Vec<(String, Vec<i32>)>)> {
    let mut cursor = 0;
    let groups = read_varint(payload, &mut cursor).expect("tag group count");
    let mut result = Vec::with_capacity(groups as usize);
    for _ in 0..groups {
        let registry = read_string(payload, &mut cursor).expect("tag registry");
        let count = read_varint(payload, &mut cursor).expect("tag count");
        let mut tags = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let name = read_string(payload, &mut cursor).expect("tag name");
            let ids = read_varint(payload, &mut cursor).expect("tag entry count");
            let mut entries = Vec::with_capacity(ids as usize);
            for _ in 0..ids {
                entries.push(read_varint(payload, &mut cursor).expect("tag entry id"));
            }
            tags.push((name, entries));
        }
        result.push((registry, tags));
    }
    assert_eq!(cursor, payload.len(), "update_tags 帧无残留字节");
    result
}

fn potion_stack(potion: &str) -> ItemStack {
    let mut stack = ItemStack::new(Registry::get().item_id("minecraft:potion").unwrap(), 1);
    stack.potion = Some(potion.to_string());
    stack
}

fn creative_slot_frame(slot: i16, stack: &ItemStack) -> Vec<u8> {
    // `ServerboundSetCreativeModeSlotPacket`：i16 BE slot + ItemStack.OPTIONAL_STREAM_CODEC
    let mut out = Vec::new();
    out.extend_from_slice(&slot.to_be_bytes());
    write_item_stack_with_components(&mut out, stack);
    out
}

fn maybe_dump_oracle(name: &str, seq: usize, payload: &[u8]) {
    let Ok(dir) = std::env::var("QEXED_VERIFY_PLAY_DUMP") else {
        return;
    };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).expect("create oracle dump dir");
    std::fs::write(dir.join(format!("{name}__{seq:03}.bin")), payload)
        .expect("write oracle frame");
}

#[test]
fn configuration_sends_vanilla_34_dynamic_registries_and_potion_tags() {
    let doc: serde_json::Value = serde_json::from_str(REGISTRIES_JSON).expect("registries.json");
    let regs = doc["registries"].as_object().expect("registries");
    assert_eq!(regs.len(), 34);
    assert_eq!(doc["entry_count"].as_i64(), Some(601));

    // 原版配置阶段不下发 item / data_component_type / potion / creative_item 等静态注册表；
    // 它们由客户端 26.4.1 内建数据提供（创造模式药水的来源）。
    for static_registry in [
        "minecraft:item",
        "minecraft:data_component_type",
        "minecraft:potion",
        "minecraft:creative_item",
        "minecraft:creative_mode_tab",
    ] {
        assert!(!regs.contains_key(static_registry), "{static_registry} 不应下发");
    }

    let mut total_entries = 0;
    for (registry_id, entries) in regs {
        let frame = registry_data_frame(registry_id, entries);
        let (decoded_id, decoded_entries) = decode_registry_data(&frame);
        assert_eq!(&decoded_id, registry_id);
        assert_eq!(decoded_entries.len(), entries.as_array().unwrap().len());
        total_entries += decoded_entries.len();
    }
    assert_eq!(total_entries, 601);

    let tags: serde_json::Value = serde_json::from_str(TAGS_JSON).expect("tags.json");
    let decoded = decode_tags(&tags_frame(&tags));
    assert_eq!(decoded.len(), 16);
    let potion_tags = decoded
        .iter()
        .find(|(name, _)| name == "minecraft:potion")
        .expect("minecraft:potion tag group")
        .1
        .clone();
    assert_eq!(potion_tags.len(), 5);
    for (name, ids) in potion_tags {
        assert!(
            ids.iter().all(|id| (0..POTION_NAMES.len() as i32).contains(id)),
            "potion tag {name} 索引越界"
        );
    }
}

#[test]
fn creative_potion_components_match_26_4_1_client_codec() {
    // 创造模式「食物与饮品」四个代表性药水：water / night_vision / swiftness / healing
    let cases = [
        ("water", 0, "item.minecraft.potion.effect.water"),
        ("night_vision", 4, "item.minecraft.potion.effect.night_vision"),
        ("swiftness", 13, "item.minecraft.potion.effect.swiftness"),
        ("healing", 24, "item.minecraft.potion.effect.healing"),
    ];
    let mut slots = vec![ItemStack::empty(); 46];
    for (index, (name, id, key)) in cases.iter().enumerate() {
        assert_eq!(potion_registry_id(name), Some(*id));
        assert_eq!(potion_name(*id), Some(*name));
        assert!(!potion_effects(name).is_empty() || *name == "water");
        assert_ne!(*key, "item.minecraft.potion.effect.empty", "{name} 不能渲染为不可合成药水");

        let stack = potion_stack(name);
        let encoded = encode_potion_contents(Some(name)).unwrap();
        let mut expected = vec![1];
        write_varint(&mut expected, *id);
        expected.extend_from_slice(&[0, 0, 0]); // customColor / customEffects / customName 均空
        assert_eq!(encoded, expected, "PotionContents.STREAM_CODEC 编码错误");
        assert_ne!(encoded.as_slice(), &POTION_CONTENTS_EMPTY[..]);
        let mut cursor = 0;
        assert_eq!(decode_potion_contents(&encoded, &mut cursor), Some(Some(*name)));
        assert_eq!(cursor, encoded.len());
        slots[9 + index] = stack;
    }

    let content = container_set_content_window_payload(0, 0, &slots, &ItemStack::empty());
    maybe_dump_oracle(PACKET_CONTAINER_SET_CONTENT.trim_start_matches("minecraft:"), 0, &content);
    let mut cursor = 0;
    assert_eq!(read_varint(&content, &mut cursor), Some(0)); // windowId
    assert_eq!(read_varint(&content, &mut cursor), Some(0)); // stateId
    assert_eq!(read_varint(&content, &mut cursor), Some(46));
    for expected in &slots {
        let decoded = read_item_stack_with_components(&content, &mut cursor)
            .expect("客户端可解码 container_set_content 药水组件");
        assert_eq!(&decoded, expected);
    }
    assert_eq!(
        read_item_stack_with_components(&content, &mut cursor),
        Some(ItemStack::empty())
    );
    assert_eq!(cursor, content.len(), "container_set_content 帧无残留字节");

    // 逐槽 container_set_slot（与创造模式拾取后的服务端回填同包型）
    for (seq, (name, _, _)) in cases.iter().enumerate() {
        let stack = potion_stack(name);
        let payload = container_set_slot_payload(9 + seq as i16, &stack);
        maybe_dump_oracle(PACKET_CONTAINER_SET_SLOT.trim_start_matches("minecraft:"), seq, &payload);
        let mut cursor = 0;
        assert_eq!(read_varint(&payload, &mut cursor), Some(0)); // containerId
        assert_eq!(read_varint(&payload, &mut cursor), Some(0)); // stateId
        assert_eq!(read_i16_be(&payload, &mut cursor), Some(9 + seq as i16));
        let decoded = read_item_stack_with_components(&payload, &mut cursor)
            .expect("客户端可解码 container_set_slot 药水组件");
        assert_eq!(decoded.potion.as_deref(), Some(*name));
        assert_eq!(cursor, payload.len());
    }
}

fn read_i16_be(bytes: &[u8], pos: &mut usize) -> Option<i16> {
    let raw = bytes.get(*pos..*pos + 2)?;
    *pos += 2;
    Some(i16::from_be_bytes([raw[0], raw[1]]))
}

#[test]
fn creative_slot_packet_roundtrip_preserves_potion_component() {
    // 客户端点击创造药水后发出的 `ServerboundSetCreativeModeSlotPacket`：
    // 若服务端忽略 DataComponentPatch 并回填无组件栈，客户端会显示「不可合成的药水 / 无效果」。
    let mut ids = Vec::new();
    for name in POTION_NAMES {
        let stack = potion_stack(name);
        let frame = creative_slot_frame(36, &stack);
        let (slot, decoded) = read_set_creative_mode_slot_payload(&frame)
            .unwrap_or_else(|| panic!("无法解码创造物品药水组件：{name}"));
        assert_eq!(slot, 36);
        assert_eq!(decoded.potion.as_deref(), Some(name));
        assert_eq!(decoded.item, stack.item);
        ids.push(potion_registry_id(name).unwrap());
    }
    assert_eq!(ids.len(), 48);
    assert_eq!(ids[0], 0);
    assert_eq!(ids[4], 4);
    assert_eq!(ids[13], 13);
    assert_eq!(ids[24], 24);
    assert_eq!(SERVERBOUND_SET_CREATIVE_MODE_SLOT, 57);
}

#[test]
fn empty_potion_contents_is_the_uncraftable_potion_symptom() {
    assert_eq!(encode_potion_contents(None), Some(POTION_CONTENTS_EMPTY.to_vec()));
    let mut cursor = 0;
    assert_eq!(decode_potion_contents(&POTION_CONTENTS_EMPTY, &mut cursor), Some(None));
    let mut stack = potion_stack("swiftness");
    stack.potion = None;
    let payload = container_set_slot_payload(36, &stack);
    let mut cursor = 0;
    let _ = read_varint(&payload, &mut cursor);
    let _ = read_varint(&payload, &mut cursor);
    let _ = read_i16_be(&payload, &mut cursor);
    let decoded = read_item_stack_with_components(&payload, &mut cursor).unwrap();
    assert_eq!(decoded.potion, None, "缺少组件即等价于 PotionContents.EMPTY");
    assert_eq!(COMPONENT_POTION_CONTENTS, 54);
}
