//! W-G 方块实体与容器 NBT 往返、`level_chunk_with_light` 与 `.mca` 存档集成测试。

use std::path::PathBuf;

use qexed_nbt::Tag;
use qexed_play_world::block_entities::{
    PACKET_BLOCK_ENTITY_DATA, TYPE_BARREL, TYPE_CHEST, TYPE_FURNACE, TYPE_SIGN,
    block_entity_data_frame,
};
use qexed_play_world::codec::{read_varint, pack_block_pos};
use qexed_play_world::furnace::FurnaceState;
use qexed_play_world::{BlockEntity, ChunkData, ItemStack, PlayWorld, Registry};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

fn id(registry: &Registry, name: &str) -> u32 {
    registry.item_id(name).unwrap_or_else(|| panic!("missing item {name}"))
}

fn test_save_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_wg_be_{}_{}_{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn chest_barrel_sign_furnace_nbt_roundtrip() {
    let r = Registry::get();
    let diamond = id(r, "minecraft:diamond");
    let iron_ingot = id(r, "minecraft:iron_ingot");
    let coal = id(r, "minecraft:coal");
    let sand = id(r, "minecraft:sand");

    let mut stack = ItemStack::new(diamond, 12);
    stack.name = "稀有宝石".into();
    stack.lore = vec!["箱子里的".into(), "自定义物品".into()];
    stack.damage = Some(3);
    stack.custom_model_data = Some(42);

    let mut chest = BlockEntity::chest(3, 64, 5, 27, Some("{\"text\":\"Loot Chest\"}"));
    let mut items = vec![ItemStack::empty(); 27];
    items[4] = stack.clone();
    items[26] = ItemStack::new(iron_ingot, 7);
    chest.set_items(&items, r);
    assert_eq!(chest.container_size(), 27);
    assert_eq!(chest.custom_name().as_deref(), Some("{\"text\":\"Loot Chest\"}"));

    let encoded = chest.to_nbt();
    let Tag::Compound(map) = &encoded else {
        panic!("chest NBT must be compound");
    };
    assert!(map.contains_key("id") && map.contains_key("x") && map.contains_key("y") && map.contains_key("z"));
    assert!(map.contains_key("Items") && map.contains_key("CustomName"));
    let restored = BlockEntity::from_nbt(&encoded).unwrap();
    assert_eq!(restored, chest);
    assert_eq!(restored.items(r)[4], stack);
    assert_eq!(restored.items(r)[26], ItemStack::new(iron_ingot, 7));
    let Tag::Compound(update) = restored.update_nbt() else {
        panic!("update nbt must be compound");
    };
    assert!(!update.contains_key("id") && !update.contains_key("x"));

    let mut barrel = BlockEntity::barrel(9, 70, -2, Some("Barrel"));
    let mut b_items = vec![ItemStack::empty(); 27];
    b_items[0] = ItemStack::new(coal, 64);
    barrel.set_items(&b_items, r);
    let barrel_back = BlockEntity::from_nbt(&barrel.to_nbt()).unwrap();
    assert_eq!(barrel_back.entity_type, TYPE_BARREL);
    assert_eq!(barrel_back.items(r)[0], ItemStack::new(coal, 64));
    assert_eq!(barrel_back.custom_name().as_deref(), Some("Barrel"));

    let mut sign = BlockEntity::sign(-4, 65, 7);
    sign.set_sign_lines(["第一行".into(), "第二行".into(), "第三行".into(), "第四行".into()]);
    let sign_back = BlockEntity::from_nbt(&sign.to_nbt()).unwrap();
    assert_eq!(sign_back.entity_type, TYPE_SIGN);
    assert_eq!(sign_back.sign_lines(), ["第一行", "第二行", "第三行", "第四行"]);

    let mut furnace = BlockEntity::furnace(6, 66, 8, Some("Smelter"));
    let mut state = FurnaceState {
        input: ItemStack::new(sand, 3),
        fuel: ItemStack::new(coal, 2),
        output: ItemStack::new(id(r, "minecraft:glass"), 5),
        burn_time: 1234,
        burn_time_total: 1600,
        cook_time: 137,
        cook_time_total: 200,
    };
    furnace.set_furnace_state(&state, r);
    let mut furnace_back = BlockEntity::from_nbt(&furnace.to_nbt()).unwrap();
    assert_eq!(furnace_back.entity_type, TYPE_FURNACE);
    assert_eq!(furnace_back.furnace_state(r), state);
    assert_eq!(furnace_back.custom_name().as_deref(), Some("Smelter"));

    // 熔炉 tick 200 次后状态变化写回 NBT
    for _ in 0..200 {
        let _ = state.tick();
    }
    furnace_back_back_state_check(&mut furnace_back, &state, r);
}

fn furnace_back_back_state_check(entity: &mut BlockEntity, expected: &FurnaceState, r: &Registry) {
    entity.set_furnace_state(expected, r);
    assert_eq!(entity.furnace_state(r), *expected);
}

#[test]
fn chunk_nbt_and_level_chunk_with_light_preserve_block_entities() {
    let r = Registry::get();
    let mut chunk = ChunkData::void(2, -3, r);
    // 区块 (2, -3) 的世界绝对原点为 (32, -48)：方块实体坐标统一使用绝对 (x, y, z)。
    let chest = BlockEntity::chest(35, 64, -43, 27, Some("Chest"));
    let sign = BlockEntity::sign(39, 65, -37);
    chunk.set_block_entity(chest.clone());
    chunk.set_block_entity(sign.clone());
    assert!(chunk.dirty);
    assert_eq!(chunk.block_entity_at(35, 64, -43), Some(&chest));

    // NBT 往返
    let bytes = chunk.to_nbt_bytes(r).unwrap();
    let (_, root) = qexed_nbt::from_slice(&bytes).unwrap();
    let Tag::Compound(map) = &root else {
        panic!("chunk root must be compound");
    };
    let Some(Tag::List(_, entries)) = map.get("block_entities") else {
        panic!("chunk NBT must contain block_entities");
    };
    assert_eq!(entries.len(), 2);
    let decoded = ChunkData::from_nbt(&bytes, r).unwrap();
    assert_eq!(decoded.block_entities.len(), 2);
    assert_eq!(decoded.block_entity_at(35, 64, -43), Some(&chest));
    assert_eq!(decoded.block_entity_at(39, 65, -37), Some(&sign));

    // 779 level_chunk_with_light 的 blockEntitiesData 段
    let payload = decoded.level_chunk_with_light_payload();
    let mut pos = 8; // chunkX + chunkZ
    let hm_count = read_varint(&payload, &mut pos).unwrap();
    assert_eq!(hm_count, 3);
    for _ in 0..hm_count {
        let ordinal = read_varint(&payload, &mut pos).unwrap();
        assert!(matches!(ordinal, 1 | 4 | 5));
        let len = read_varint(&payload, &mut pos).unwrap();
        pos += (len as usize) * 8;
    }
    let sections_len = read_varint(&payload, &mut pos).unwrap() as usize;
    pos += sections_len;
    let be_count = read_varint(&payload, &mut pos).unwrap();
    assert_eq!(be_count, 2);
    let first = &decoded.block_entities[0];
    let packed_xz = payload[pos];
    assert_eq!(packed_xz, (((first.x & 15) << 4) | (first.z & 15)) as u8);
    pos += 1;
    let y = i16::from_be_bytes([payload[pos], payload[pos + 1]]);
    pos += 2;
    assert_eq!(y as i32, first.y);
    let entity_type = read_varint(&payload, &mut pos).unwrap();
    assert_eq!(entity_type, first.entity_type);
    assert_eq!(entity_type, TYPE_CHEST);
    assert_eq!(payload[pos], 0x0a); // Optional<CompoundTag>：present = 匿名 NBT 根类型 TAG_Compound
    let mut slice = &payload[pos..];
    let mut reader = qexed_packet::PacketReader::new(&mut slice);
    let nbt = reader
        .deserialize::<qexed_packet::net_types::OptionalNbt>()
        .unwrap()
        .0
        .expect("block entity NBT present");
    let Tag::Compound(nbt_map) = &nbt else {
        panic!("block entity NBT must be compound");
    };
    assert!(nbt_map.contains_key("Items") && nbt_map.contains_key("CustomName"));
    assert!(!nbt_map.contains_key("id") && !nbt_map.contains_key("x"));

    // minecraft:block_entity_data 包同步段
    let (name, frame) = block_entity_data_frame(&chest);
    assert_eq!(name, PACKET_BLOCK_ENTITY_DATA);
    let mut fpos = 0;
    let packed = i64::from_be_bytes(frame[0..8].try_into().unwrap());
    fpos += 8;
    assert_eq!(qexed_play_world::codec::unpack_block_pos(packed), (35, 64, -43));
    assert_eq!(pack_block_pos(35, 64, -43), packed);
    assert_eq!(read_varint(&frame, &mut fpos).unwrap(), TYPE_CHEST);
    assert_eq!(frame[fpos], 0x0a);
    let mut slice = &frame[fpos..];
    let mut reader = qexed_packet::PacketReader::new(&mut slice);
    let update_nbt = reader
        .deserialize::<qexed_packet::net_types::OptionalNbt>()
        .unwrap()
        .0
        .expect("update NBT present");
    assert_eq!(update_nbt, chest.update_nbt());
}

#[test]
fn mca_region_reload_does_not_lose_container_contents_or_furnace_progress() {
    let r = Registry::get();
    let dir = test_save_dir("region");
    let dim = "qexed:be_lobby";
    let chest = {
        let mut e = BlockEntity::chest(4, 64, 6, 27, Some("Persisted Chest"));
        let mut items = vec![ItemStack::empty(); 27];
        items[0] = ItemStack::new(id(r, "minecraft:diamond"), 21);
        items[10] = ItemStack::new(id(r, "minecraft:cooked_beef"), 9);
        e.set_items(&items, r);
        e
    };
    let mut furnace = BlockEntity::furnace(7, 64, 6, Some("Persisted Furnace"));
    let mut state = FurnaceState {
        input: ItemStack::new(id(r, "minecraft:raw_iron"), 4),
        fuel: ItemStack::new(id(r, "minecraft:coal"), 3),
        output: ItemStack::new(id(r, "minecraft:iron_ingot"), 1),
        burn_time: 888,
        burn_time_total: 1600,
        cook_time: 55,
        cook_time_total: 200,
    };
    furnace.set_furnace_state(&state, r);
    let mut sign = BlockEntity::sign(9, 64, 6);
    sign.set_sign_lines(["保留".into(), "告示牌".into(), String::new(), String::new()]);
    let mut barrel = BlockEntity::barrel(11, 64, 6, Some("Loot Barrel"));
    let mut b_items = vec![ItemStack::empty(); 27];
    b_items[3] = ItemStack::new(id(r, "minecraft:emerald"), 17);
    barrel.set_items(&b_items, r);

    {
        let world = PlayWorld::with_save_dir(CoreSdk::default(), 0, Some(dir.clone()));
        let frames = world.set_block_entity(dim, chest.clone());
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].0, PACKET_BLOCK_ENTITY_DATA);
        let _ = world.set_block_entity(dim, furnace.clone());
        let _ = world.set_block_entity(dim, sign.clone());
        let _ = world.set_block_entity(dim, barrel.clone());
        assert_eq!(world.block_entity(dim, 4, 64, 6), Some(chest.clone()));
        // 推进 1 tick 后落盘
        assert!(world.tick_furnace_at(dim, 7, 64, 6));
        let _ = state.tick();
        assert_eq!(world.furnace_state_at(dim, 7, 64, 6), Some(state.clone()));
        world.flush_dirty_chunks();
    }

    // 直接检查 .mca 区块载荷含 block_entities
    let region = qexed_world::region::region_path(&qexed_play_world::dimension::region_dir(&dir, dim), 0, 0);
    let raw = qexed_world::region::read_chunk(&region, 0, 0)
        .unwrap()
        .expect("chunk must be written");
    let (_, tag) = qexed_nbt::from_slice(&raw).unwrap();
    let Tag::Compound(map) = &tag else {
        panic!("saved chunk must be compound");
    };
    assert!(matches!(
        map.get("block_entities"),
        Some(Tag::List(_, list)) if list.len() == 4
    ));

    // 重新加载世界，容器内容与熔炉进度不丢
    let reloaded = PlayWorld::with_save_dir(CoreSdk::default(), 0, Some(dir.clone()));
    let chest_back = reloaded.block_entity(dim, 4, 64, 6).unwrap();
    assert_eq!(chest_back, chest);
    assert_eq!(chest_back.items(r)[0], ItemStack::new(id(r, "minecraft:diamond"), 21));
    assert_eq!(chest_back.items(r)[10], ItemStack::new(id(r, "minecraft:cooked_beef"), 9));
    assert_eq!(chest_back.custom_name().as_deref(), Some("Persisted Chest"));
    let furnace_back = reloaded.furnace_state_at(dim, 7, 64, 6).unwrap();
    assert_eq!(furnace_back, state);
    assert_eq!(reloaded.block_entity(dim, 9, 64, 6).unwrap().sign_lines()[0], "保留");
    assert_eq!(reloaded.block_entity(dim, 11, 64, 6).unwrap().items(r)[3], ItemStack::new(id(r, "minecraft:emerald"), 17));

    // 世界 tick 继续推进已加载熔炉并输出 block_entity_data 帧
    let alice = Uuid::from_u128(808);
    let _ = reloaded.spawn_frames_for(&alice, "Alice");
    for t in 1..=200 {
        reloaded.on_tick_for(&alice, t);
    }
    let after = reloaded.furnace_state_at(dim, 7, 64, 6).unwrap();
    assert_eq!(after.output.item, id(r, "minecraft:iron_ingot"));
    assert_eq!(after.output.count, 2);
    assert_eq!(after.input.count, 3);

    let _ = std::fs::remove_dir_all(&dir);
}
