//! 协议 779（26.4.1）画 / 物品展示框 / 发光展示框 放置与实体帧回归测试。
//! 全程自造 779 帧、无 TCP、无虚拟玩家身份；通过 `#[path]` 直接加载尚待主会话接线的纯模块。

#![allow(dead_code)]

#[path = "../../src/world/paintings.rs"]
mod paintings;

use paintings::{
    attachment_pos, entity_type_id_from_tsv, frame_support_cell, in_build_height,
    is_supporting_surface, item_id_from_tsv, pack_degrees, painting_support_cells, parse_add_entity_payload,
    parse_set_entity_data_payload, place_hanging, resolve_facing, rotate_framed_item, validate_placement,
    DecorationKind, Facing, FramedItem, HangingEntityState, HangingEntityStore, MemoryHangingEntityStore,
    PaintingVariant, PlaceRequest, PlacementError, PAINTING_VARIANTS, PACKET_ADD_ENTITY,
    PACKET_REMOVE_ENTITIES, PACKET_SET_ENTITY_DATA, FACING_KEEP, ENTITY_DATA_INDEX_DIRECTION,
    ENTITY_DATA_INDEX_FLAGS, ENTITY_DATA_INDEX_FRAME_ITEM, ENTITY_DATA_INDEX_FRAME_ROTATION,
    ENTITY_DATA_INDEX_PAINTING_VARIANT, ENTITY_DATA_SERIALIZER_BYTE, ENTITY_DATA_SERIALIZER_DIRECTION,
    ENTITY_DATA_SERIALIZER_INT, ENTITY_DATA_SERIALIZER_ITEM_STACK, ENTITY_DATA_SERIALIZER_PAINTING_VARIANT,
    SHARED_FLAG_INVISIBLE, ENTITY_TYPE_ID_GLOW_ITEM_FRAME, ENTITY_TYPE_ID_ITEM_FRAME,
    ENTITY_TYPE_ID_PAINTING, ITEM_FRAME_ROTATIONS,
};

/// 自造 26.4.1 方块查询：除指定区域外均为空气。
fn wall(x: i32, y: i32, z: i32, stone: &[(i32, i32, i32)]) -> &'static str {
    if stone.contains(&(x, y, z)) {
        "minecraft:stone"
    } else {
        "minecraft:air"
    }
}

fn stone_wall(_pos: &(i32, i32, i32)) -> bool {
    is_supporting_surface("minecraft:stone")
}

fn frames_of<'a>(
    frames: &'a [(&'static str, Vec<u8>)],
    name: &'static str,
) -> Vec<&'a [u8]> {
    frames
        .iter()
        .filter(|(frame_name, _)| *frame_name == name)
        .map(|(_, payload)| payload.as_slice())
        .collect()
}

fn painting_request<'a>(raw_facing: u8, variant: Option<PaintingVariant>) -> PlaceRequest<'a> {
    PlaceRequest {
        kind: DecorationKind::Painting,
        clicked_pos: (10, 64, 10),
        raw_facing,
        yaw_degrees: 0.0,
        painting_variant: variant,
        framed_item: None,
        item_rotation: 0,
        invisible: false,
        dimension: "minecraft:overworld",
    }
}

fn frame_request<'a>(kind: DecorationKind, raw_facing: u8) -> PlaceRequest<'a> {
    PlaceRequest {
        kind,
        clicked_pos: (10, 64, 10),
        raw_facing,
        yaw_degrees: 0.0,
        painting_variant: None,
        framed_item: None,
        item_rotation: 0,
        invisible: false,
        dimension: "minecraft:overworld",
    }
}

#[test]
fn registry_779_ids_align_with_official_tsv() {
    assert_eq!(entity_type_id_from_tsv("minecraft:painting"), Some(ENTITY_TYPE_ID_PAINTING));
    assert_eq!(entity_type_id_from_tsv("minecraft:item_frame"), Some(ENTITY_TYPE_ID_ITEM_FRAME));
    assert_eq!(
        entity_type_id_from_tsv("minecraft:glow_item_frame"),
        Some(ENTITY_TYPE_ID_GLOW_ITEM_FRAME)
    );
    for kind in [
        DecorationKind::Painting,
        DecorationKind::ItemFrame,
        DecorationKind::GlowItemFrame,
    ] {
        assert_eq!(kind.registry_entity_type_id(), Some(kind.entity_type_id()));
    }
    assert_eq!(item_id_from_tsv("minecraft:painting"), Some(1122));
    assert_eq!(item_id_from_tsv("minecraft:item_frame"), Some(1400));
    assert_eq!(item_id_from_tsv("minecraft:glow_item_frame"), Some(1401));
    assert_eq!(DecorationKind::from_item_id(1122), Some(DecorationKind::Painting));
    assert_eq!(DecorationKind::from_item_id(1400), Some(DecorationKind::ItemFrame));
    assert_eq!(DecorationKind::from_item_id(1401), Some(DecorationKind::GlowItemFrame));
    // 画与展示框物品均为非方块物品（items.tsv 中 block_state_id = -1），
    // 这正是现有 handle_use_item_on_for 只走方块放置分支而失效的根因。
    assert_eq!(PAINTING_VARIANTS.len(), 51);
    assert_eq!(PAINTING_VARIANTS.iter().filter(|v| v.placeable).count(), 47);
    assert_eq!(PaintingVariant::by_name("minecraft:kebab"), Some(PaintingVariant { name: "kebab", width: 1, height: 1, placeable: true }));
    assert_eq!(PaintingVariant::by_name("fire").map(|v| v.placeable), Some(false));
}

#[test]
fn painting_placement_uses_max_valid_variant_and_779_entity_frame() {
    let storage = MemoryHangingEntityStore::new();
    // 点击 (10,64,11) 的 SOUTH 面 -> 贴附格 (10,64,12)，支撑墙位于 z=11。
    let wall_blocks: Vec<(i32, i32, i32)> = (8..=12).flat_map(|x| (62..=66).map(move |y| (x, y, 11))).collect();
    let is_solid = |pos: &(i32, i32, i32)| is_supporting_surface(wall(pos.0, pos.1, pos.2, &wall_blocks));
    let mut request = painting_request(3, None);
    request.clicked_pos = (10, 64, 11);
    let outcome = place_hanging(&request, is_solid, &storage).expect("4x4 wall fits a 4x4 painting");

    assert_eq!(outcome.state.kind, DecorationKind::Painting);
    assert_eq!(outcome.state.attachment_pos, (10, 64, 12));
    assert_eq!(outcome.state.facing, Facing::South);
    assert_eq!(outcome.state.painting_variant.map(|v| v.area()), Some(16));
    assert_eq!(outcome.support_cells.len(), 16);
    assert_eq!(outcome.state.uuid[6] & 0xf0, 0x40);
    assert_eq!(outcome.state.uuid[8] & 0xc0, 0x80);

    let add_frames = frames_of(&outcome.frames, PACKET_ADD_ENTITY);
    assert_eq!(add_frames.len(), 1);
    let add = parse_add_entity_payload(add_frames[0]).expect("valid 779 add_entity payload");
    assert_eq!(add.entity_id, outcome.state.entity_id);
    assert_eq!(add.uuid, outcome.state.uuid);
    assert_eq!(add.type_id, ENTITY_TYPE_ID_PAINTING);
    assert_eq!((add.x, add.y, add.z), (10.0, 64.0, 12.0));
    assert_eq!(add.movement_tag, 0x00);
    assert_eq!(add.x_rot, 0);
    assert_eq!(add.y_rot, 0); // SOUTH -> get2DDataValue=0 -> 0°
    assert_eq!(add.y_head_rot, 0);
    assert_eq!(add.data, 3); // Direction.SOUTH.get3DDataValue()

    let data_frames = frames_of(&outcome.frames, PACKET_SET_ENTITY_DATA);
    assert_eq!(data_frames.len(), 1);
    let (entity_id, fields) = parse_set_entity_data_payload(data_frames[0]).expect("valid set_entity_data");
    assert_eq!(entity_id, outcome.state.entity_id);
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].index, ENTITY_DATA_INDEX_DIRECTION);
    assert_eq!(fields[0].serializer, ENTITY_DATA_SERIALIZER_DIRECTION);
    assert_eq!(fields[0].value, vec![3]);
    assert_eq!(fields[1].index, ENTITY_DATA_INDEX_PAINTING_VARIANT);
    assert_eq!(fields[1].serializer, ENTITY_DATA_SERIALIZER_PAINTING_VARIANT);
    assert_eq!(fields[1].value[0], 0); // direct holder

    let recovered = storage.get(outcome.state.entity_id);
    assert_eq!(recovered.as_ref(), Some(&outcome.state));
    assert_eq!(storage.len(), 1);
    let mut seen = 0;
    storage.for_each_in_chunk("minecraft:overworld", 0, 0, &mut |state| {
        assert_eq!(state.entity_id, outcome.state.entity_id);
        seen += 1;
    });
    assert_eq!(seen, 1);
}

#[test]
fn painting_preset_variant_and_support_geometry_for_all_horizontal_facings() {
    let storage = MemoryHangingEntityStore::new();
    let kebab = PaintingVariant::by_name("minecraft:kebab").unwrap();
    // 单格支撑墙：预设 1x1 画可以放下，随机选择则找不到不与既有画重叠的画布而拒绝。
    let mut preset = painting_request(3, Some(kebab));
    preset.clicked_pos = (10, 64, 11);
    let outcome = place_hanging(&preset, stone_wall, &storage).expect("preset 1x1 fits");
    assert_eq!(outcome.state.painting_variant, Some(kebab));
    assert_eq!(outcome.support_cells, vec![(10, 64, 11)]);

    let mut random = painting_request(3, None);
    random.clicked_pos = (10, 64, 11);
    assert_eq!(
        place_hanging(&random, stone_wall, &storage).unwrap_err(),
        PlacementError::OverlappingHangingEntity
    );
    let empty_store = MemoryHangingEntityStore::new();
    assert_eq!(
        place_hanging(&random, |_| false, &empty_store).unwrap_err(),
        PlacementError::NoValidPaintingVariant
    );

    // 4 个水平朝向的支撑墙格与 779 data / yRot 对应关系。
    let expected = [
        (Facing::North, 2, 128, (10, 64, 10), (10, 64, 11)),
        (Facing::South, 3, 0, (10, 64, 12), (10, 64, 11)),
        (Facing::West, 4, 64, (10, 64, 10), (11, 64, 10)),
        (Facing::East, 5, 192, (10, 64, 10), (9, 64, 10)),
    ];
    for (facing, three_d, y_rot, attached, support) in expected {
        let cells = painting_support_cells(attached, facing, kebab).unwrap();
        assert_eq!(cells, vec![support], "facing {facing:?} support cell");
        let state = HangingEntityState {
            entity_id: 100 + three_d,
            uuid: [0u8; 16],
            kind: DecorationKind::Painting,
            dimension: "minecraft:overworld".to_string(),
            attachment_pos: attached,
            facing,
            painting_variant: Some(kebab),
            framed_item: FramedItem::empty(),
            item_rotation: 0,
            invisible: false,
        };
        let add = parse_add_entity_payload(&state.add_entity_payload()).unwrap();
        assert_eq!(add.data, three_d);
        assert_eq!(add.y_rot, y_rot);
    }
}

#[test]
fn painting_keep_facing_override_and_illegal_facing_rejection() {
    // KEEP (255) 按玩家 yaw 覆盖朝向，贴附格取点击格自身。
    assert_eq!(resolve_facing(FACING_KEEP, 90.0).unwrap(), Facing::West);
    assert_eq!(resolve_facing(FACING_KEEP, 180.0).unwrap(), Facing::North);
    assert_eq!(resolve_facing(FACING_KEEP, -90.0).unwrap(), Facing::East);
    assert_eq!(attachment_pos((10, 64, 10), FACING_KEEP, 90.0).unwrap(), (10, 64, 10));

    let store = MemoryHangingEntityStore::new();
    let mut request = painting_request(FACING_KEEP, Some(PaintingVariant::by_name("kebab").unwrap()));
    request.yaw_degrees = 90.0; // WEST -> 支撑墙在 x=11
    let solid = |pos: &(i32, i32, i32)| *pos == (11, 64, 10);
    let outcome = place_hanging(&request, solid, &store).expect("KEEP facing resolves to WEST");
    assert_eq!(outcome.state.facing, Facing::West);
    assert_eq!(outcome.state.attachment_pos, (10, 64, 10));
    assert_eq!(outcome.support_cells, vec![(11, 64, 10)]);
    let add = parse_add_entity_payload(frames_of(&outcome.frames, PACKET_ADD_ENTITY)[0]).unwrap();
    assert_eq!(add.data, 4);
    assert_eq!(add.y_rot, 64);

    // 画仅允许水平朝向；UP/DOWN 与非法朝向字节均安全拒绝。
    for raw in [0u8, 1, 6, 7, 254] {
        let req = painting_request(raw, None);
        assert_eq!(
            validate_placement(&req, stone_wall, &store, 1, [0u8; 16]).unwrap_err(),
            PlacementError::InvalidFacing(raw)
        );
    }
}

#[test]
fn item_frame_and_glow_item_frame_all_six_facings() {
    let store = MemoryHangingEntityStore::new();
    // 26.4.1 期望：DOWN/UP 的 xRot=-90*axisStep，水平方向 yRot=90*get2DDataValue。
    let expected = [
        (Facing::Down, 0, 64, 0),
        (Facing::Up, 1, 192, 0),
        (Facing::North, 2, 0, 128),
        (Facing::South, 3, 0, 0),
        (Facing::West, 4, 0, 64),
        (Facing::East, 5, 0, 192),
    ];
    for (facing, three_d, x_rot, y_rot) in expected {
        let mut request = frame_request(DecorationKind::ItemFrame, three_d);
        request.clicked_pos = (10, 64, 10);
        // 6 个方向的支撑格均为被点击的墙块本身。
        let wall_cell = (10, 64, 10);
        let solid = |pos: &(i32, i32, i32)| *pos == wall_cell;
        let (dx, dy, dz) = facing.normal();
        let outcome = place_hanging(&request, solid, &store).unwrap_or_else(|e| panic!("{facing:?}: {e}"));
        assert_eq!(outcome.state.facing, facing);
        assert_eq!(outcome.support_cells, vec![wall_cell]);
        let add = parse_add_entity_payload(frames_of(&outcome.frames, PACKET_ADD_ENTITY)[0]).unwrap();
        assert_eq!(add.type_id, ENTITY_TYPE_ID_ITEM_FRAME);
        assert_eq!(add.data, i32::from(three_d));
        assert_eq!(add.x_rot, x_rot);
        assert_eq!(add.y_rot, y_rot);
        assert_eq!(add.y_head_rot, 0);
        assert_eq!(add.movement_tag, 0);
        assert_eq!(
            (add.x, add.y, add.z),
            (
                (10 + dx) as f64,
                (64 + dy) as f64,
                (10 + dz) as f64
            )
        );
        let (_, fields) = parse_set_entity_data_payload(frames_of(&outcome.frames, PACKET_SET_ENTITY_DATA)[0]).unwrap();
        assert!(fields.iter().any(|f| f.index == ENTITY_DATA_INDEX_FRAME_ITEM
            && f.serializer == ENTITY_DATA_SERIALIZER_ITEM_STACK
            && f.value == vec![0]));
        assert!(fields.iter().any(|f| f.index == ENTITY_DATA_INDEX_FRAME_ROTATION
            && f.serializer == ENTITY_DATA_SERIALIZER_INT
            && f.value == vec![0]));
        assert_eq!(frame_support_cell(outcome.state.attachment_pos, facing), wall_cell);
    }

    let mut glow = frame_request(DecorationKind::GlowItemFrame, 3);
    glow.clicked_pos = (20, 64, 10); // 独立墙块，避免与六方向测试框重叠
    glow.framed_item = Some(FramedItem::simple(1, 1).unwrap());
    glow.item_rotation = 3;
    glow.invisible = true;
    let outcome = place_hanging(&glow, stone_wall, &store).expect("glow item frame fits");
    let add = parse_add_entity_payload(frames_of(&outcome.frames, PACKET_ADD_ENTITY)[0]).unwrap();
    assert_eq!(add.type_id, ENTITY_TYPE_ID_GLOW_ITEM_FRAME);
    assert_eq!(add.data, 3);
    let (_, fields) = parse_set_entity_data_payload(frames_of(&outcome.frames, PACKET_SET_ENTITY_DATA)[0]).unwrap();
    assert_eq!(fields.len(), 4);
    assert_eq!(fields[0].index, ENTITY_DATA_INDEX_FLAGS);
    assert_eq!(fields[0].serializer, ENTITY_DATA_SERIALIZER_BYTE);
    assert_eq!(fields[0].value, vec![SHARED_FLAG_INVISIBLE]);
    assert_eq!(fields[1].index, ENTITY_DATA_INDEX_DIRECTION);
    assert_eq!(fields[1].serializer, ENTITY_DATA_SERIALIZER_DIRECTION);
    assert_eq!(fields[1].value, vec![3]);
    assert_eq!(fields[2].index, ENTITY_DATA_INDEX_FRAME_ITEM);
    assert_eq!(fields[2].serializer, ENTITY_DATA_SERIALIZER_ITEM_STACK);
    assert_eq!(fields[2].value, vec![1, 1, 0, 0]); // count=1, item=1(stone), empty patch
    assert_eq!(fields[3].index, ENTITY_DATA_INDEX_FRAME_ROTATION);
    assert_eq!(fields[3].serializer, ENTITY_DATA_SERIALIZER_INT);
    assert_eq!(fields[3].value, vec![3]);

    let original = outcome.state.clone();
    let mut state = outcome.state;
    assert_eq!(rotate_framed_item(&mut state, 6), 1);
    assert_eq!(state.item_rotation, 1);
    assert_eq!(rotate_framed_item(&mut state, -2), ITEM_FRAME_ROTATIONS - 1);
    assert_eq!(store.remove(state.entity_id), Some(original));
    assert_eq!(state.remove_frame().0, PACKET_REMOVE_ENTITIES);
    assert_eq!(store.get(state.entity_id), None);
}

#[test]
fn illegal_wall_positions_and_overlaps_are_rejected() {
    let store = MemoryHangingEntityStore::new();
    let mut request = frame_request(DecorationKind::ItemFrame, 3);
    request.clicked_pos = (10, 64, 11); // 支撑墙为 (10,64,11)

    assert_eq!(
        validate_placement(&request, |_| false, &store, 77, [0u8; 16]).unwrap_err(),
        PlacementError::UnsupportedSurface((10, 64, 11))
    );
    assert_eq!(
        validate_placement(&request, |_| true, &store, 0, [0u8; 16]).unwrap_err(),
        PlacementError::InvalidEntityId(0)
    );

    let mut out_of_height = request.clone();
    out_of_height.clicked_pos = (10, 319, 10); // UP 面贴附格 y=320 > MAX_Y
    out_of_height.raw_facing = 1;
    assert_eq!(
        validate_placement(&out_of_height, |_| true, &store, 77, [0u8; 16]).unwrap_err(),
        PlacementError::OutOfBuildHeight((10, 320, 10))
    );
    assert!(!in_build_height((0, 320, 0)));
    assert!(in_build_height((0, -64, 0)));

    let mut bad_rotation = request.clone();
    bad_rotation.item_rotation = 8;
    assert_eq!(
        validate_placement(&bad_rotation, stone_wall, &store, 77, [0u8; 16]).unwrap_err(),
        PlacementError::InvalidItemRotation(8)
    );

    let first = place_hanging(&request, stone_wall, &store).expect("first frame");
    // 相同朝向、相同贴附格重叠 -> 拒绝（canCoexist 语义）。
    assert_eq!(
        place_hanging(&request, stone_wall, &store).unwrap_err(),
        PlacementError::OverlappingHangingEntity
    );
    // 同一墙块不同朝向可以共存（各面贴附格不同）。
    let mut opposite = request.clone();
    opposite.raw_facing = 2; // NORTH -> 贴附格 (10,64,10)，支撑墙 (10,64,11)
    let second = place_hanging(&opposite, stone_wall, &store).expect("opposite face frame");
    assert_ne!(first.state.entity_id, second.state.entity_id);
    assert_eq!(store.len(), 2);

    // 画与展示框同样按支撑格重叠拒绝（NORTH 面支撑墙为 (10,64,11)）。
    let mut painting = painting_request(2, Some(PaintingVariant::by_name("kebab").unwrap()));
    painting.clicked_pos = (10, 64, 11);
    assert_eq!(
        place_hanging(&painting, stone_wall, &store).unwrap_err(),
        PlacementError::OverlappingHangingEntity
    );
}

#[test]
fn degrees_codec_matches_mth_pack_unpack() {
    assert_eq!(pack_degrees(0.0), 0);
    assert_eq!(pack_degrees(90.0), 64);
    assert_eq!(pack_degrees(180.0), 128);
    assert_eq!(pack_degrees(270.0), 192);
    assert_eq!(pack_degrees(-90.0), 192);
    assert_eq!(paintings::unpack_degrees(pack_degrees(90.0)), 90.0);
}
