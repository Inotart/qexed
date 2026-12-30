//! PlayWorld 宿主行为测试公共夹具（从原 `tests_host` 原样迁移）。

use super::*;
use crate::codec::{SERVERBOUND_MOVE_PLAYER_POS, pack_block_pos, write_varint};
use std::sync::Mutex as StdMutex;

    pub(super) static TEST_LOCK: StdMutex<()> = StdMutex::new(());

    /// 仅含 `xPos/zPos/sections` 的全空气 779 区块 NBT，供无插件引擎单元测试使用。
    pub(super) fn air_chunk_nbt(cx: i32, cz: i32) -> Vec<u8> {
        let mut root = HashMap::new();
        root.insert("xPos".to_string(), qexed_nbt::Tag::Int(cx));
        root.insert("zPos".to_string(), qexed_nbt::Tag::Int(cz));
        root.insert(
            "sections".to_string(),
            qexed_nbt::Tag::List(
                qexed_nbt::ListHeader {
                    tag_id: 0x0a,
                    length: 0,
                },
                Vec::new().into(),
            ),
        );
        qexed_nbt::named::to_vec("", &qexed_nbt::Tag::Compound(root.into())).unwrap()
    }

    pub(super) fn test_world(menus: Menus) -> Arc<PlayWorld> {
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, menus);
        for dim in [OVERWORLD, "qexed:xiangqi_lobby"] {
            for cx in -1..=1 {
                for cz in -1..=1 {
                    let data =
                        ChunkData::from_nbt(&air_chunk_nbt(cx, cz), world.registry()).unwrap();
                    world.insert_chunk(dim, cx, cz, data);
                }
            }
        }
        world
    }

    pub(super) fn test_world_with_save(save: std::path::PathBuf) -> Arc<PlayWorld> {
        let world = PlayWorld::with_menus_admin(
            CoreSdk::default(),
            0,
            Some(save.clone()),
            Menus::default(),
            Some(save),
            false,
        );
        for dim in [OVERWORLD, "qexed:xiangqi_lobby"] {
            for cx in -1..=1 {
                for cz in -1..=1 {
                    let data =
                        ChunkData::from_nbt(&air_chunk_nbt(cx, cz), world.registry()).unwrap();
                    world.insert_chunk(dim, cx, cz, data);
                }
            }
        }
        world
    }

    pub(super) fn inbound(id: i32, body: &[u8]) -> BytesMut {
        let mut out = Vec::new();
        write_varint(&mut out, id);
        out.extend_from_slice(body);
        BytesMut::from(&out[..])
    }

    pub(super) fn container_click(container_id: i32, slot: i16, button: u8) -> BytesMut {
        container_click_with_input(container_id, slot, button, 0)
    }

    pub(super) fn container_click_with_input(
        container_id: i32,
        slot: i16,
        button: u8,
        input: i32,
    ) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, container_id);
        write_varint(&mut body, 0);
        body.extend_from_slice(&slot.to_be_bytes());
        body.push(button);
        write_varint(&mut body, input);
        inbound(SERVERBOUND_CONTAINER_CLICK, &body)
    }

    pub(super) fn move_player(x: f64, y: f64, z: f64, on_ground: bool) -> BytesMut {
        let mut body = Vec::new();
        body.extend_from_slice(&x.to_be_bytes());
        body.extend_from_slice(&y.to_be_bytes());
        body.extend_from_slice(&z.to_be_bytes());
        body.push(u8::from(on_ground));
        inbound(SERVERBOUND_MOVE_PLAYER_POS, &body)
    }

    pub(super) fn use_item(hand: i32, sequence: i32) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, hand);
        write_varint(&mut body, sequence);
        body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
        body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
        inbound(SERVERBOUND_USE_ITEM, &body)
    }

    pub(super) fn use_item_on(hand: i32, pos: (i32, i32, i32), direction: u8, sequence: i32) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, hand);
        body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
        body.push(direction);
        for _ in 0..3 {
            body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
        }
        body.push(0);
        body.push(0);
        write_varint(&mut body, sequence);
        inbound(SERVERBOUND_USE_ITEM_ON, &body)
    }

    pub(super) fn frame_count(frames: &ReplyFrames, name: &'static str) -> usize {
        frames.iter().filter(|(id, _)| *id == name).count()
    }

    /// 从 JSON 构造外部动作，同时验证中性桥协议兼容。
    pub(super) fn action_from_json(json: &str) -> ExternalAction {
        qexed_plugin_api::ActionBatch::from_json(format!(r#"{{"actions":[{json}]}}"#).as_bytes())
            .unwrap()
            .actions
            .remove(0)
    }

    pub(super) fn system_texts(frames: &ReplyFrames) -> Vec<String> {
        frames
            .iter()
            .filter(|(id, _)| *id == PACKET_SYSTEM_CHAT)
            .filter_map(|(_, payload)| {
                let mut pos = 2;
                let len = read_varint(payload, &mut pos)? as usize;
                std::str::from_utf8(&payload[pos..pos + len])
                    .ok()
                    .map(str::to_string)
            })
            .collect()
    }

    pub(super) fn first_varint(payload: &[u8]) -> i32 {
        let mut pos = 0;
        read_varint(payload, &mut pos).unwrap()
    }

    pub(super) fn menu_config() -> Menus {
        Menus::from_toml(
            r#"
[menus]
enable = true

[[menus.chests]]
id = "xiangqi_select"
title = "中国象棋"
rows = 3

[[menus.chests.items]]
slot = 10
item = "red_concrete"
name = "开始人机对弈"
[menus.chests.items.action]
kind = "command"
target = "/xiangqi bot"

[[menus.chests.items]]
slot = 14
item = "paper"
name = "更多"
[menus.chests.items.action]
kind = "open_menu"
target = "sub_menu"

[[menus.chests]]
id = "sub_menu"
title = "子菜单"
rows = 3

[[menus.chests.items]]
slot = 10
item = "paper"
name = "返回"
[menus.chests.items.action]
kind = "transfer"
target = "127.0.0.1:25566"
message = "正在跳转"
"#,
        )
        .unwrap()
    }

    pub(super) fn player_action(action: i32, pos: (i32, i32, i32), sequence: i32) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, action);
        body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
        body.push(1);
        write_varint(&mut body, sequence);
        inbound(SERVERBOUND_PLAYER_ACTION, &body)
    }

    pub(super) fn edit_region(
        id: &str,
        dimension: &str,
        min: (i32, i32, i32),
        max: (i32, i32, i32),
        allow_player_break: bool,
        allow_player_place: bool,
        allow_plugin_write: bool,
    ) -> EditRegion {
        EditRegion {
            id: id.into(),
            dimension: dimension.into(),
            min_x: min.0,
            max_x: max.0,
            min_y: min.1,
            max_y: max.1,
            min_z: min.2,
            max_z: max.2,
            allow_player_break,
            allow_player_place,
            allow_plugin_write,
            runtime_only: true,
        }
    }

    pub(super) fn block_update_state(payload: &[u8]) -> u32 {
        let mut pos = 8;
        read_varint(payload, &mut pos).unwrap() as u32
    }

    pub(super) fn make_survival_with_empty_inventory(world: &Arc<PlayWorld>, uuid: &Uuid) {
        let _ = world.set_game_mode_for(uuid, GameMode::Survival);
        let mut players = world.players.lock_shard(uuid);
        let session = players.get_mut(uuid).unwrap();
        let size = session.inventory.pairs().len();
        for slot in 0..size {
            session.inventory.set(slot, ItemStack::empty());
        }
    }

