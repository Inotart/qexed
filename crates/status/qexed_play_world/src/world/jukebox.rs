//! 26.4.1 `JukeboxBlock` / `JukeboxBlockEntity` / `JukeboxPlayable` 服务端交互。
//!
//! 对照 `joined-26.4.1.jar` 官方映射字节码：
//! - `JukeboxBlock.useItemOn`：`has_record=true` → `TRY_WITH_EMPTY_HAND`（客户端空手重试弹出）；
//!   `has_record=false` → `JukeboxPlayable.tryInsertIntoJukebox`。
//! - `JukeboxPlayable.tryInsertIntoJukebox`：要求物品带 `JUKEBOX_PLAYABLE` 组件（原版音乐唱片），
//!   消耗 1 个 → `JukeboxBlockEntity.setTheItem`。
//! - `JukeboxBlockEntity.setTheItem` → `notifyItemChangedInJukebox(true)`（`setBlock` flag=2）
//!   + `JukeboxSongPlayer.play` → `levelEvent(1010, pos, jukebox_song 注册表 ID)`。
//! - `JukeboxBlockEntity.popOutTheItem` → `removeTheItem()` → `notifyItemChangedInJukebox(false)`
//!   + `JukeboxSongPlayer.stop` → `levelEvent(1011, pos, 0)` + 以 `(0.5, 1.01, 0.5)` 生成掉落物。
//! - `JukeboxBlock.ownSignal`：仅播放（`has_record=true`）时红石信号为 15。

use std::sync::Arc;

use qexed_nbt::Tag;

use super::*;

/// `BlockEntityTypes.JUKEBOX` 在 26.4.1 注册表中的 ID（FURNACE=0, CHEST=1,
/// TRAPPED_CHEST=2, ENDER_CHEST=3, JUKEBOX=4）。
pub const TYPE_JUKEBOX: i32 = 4;

/// 26.4.1 内置数据包 `data/minecraft/jukebox_song/*.json` 按资源名字典序的注册表 ID。
/// `JukeboxSongPlayer.play` 把此 ID 写入 1010 level event 的 `data` 字段；
/// 客户端 `LevelEventHandler.levelEvent` 通过 `Registries.JUKEBOX_SONG.get(data)` 播放曲目。
const JUKEBOX_SONGS: &[&str] = &[
    "11",
    "13",
    "5",
    "blocks",
    "bounce",
    "cat",
    "chirp",
    "creator",
    "creator_music_box",
    "far",
    "flurry",
    "lava_chicken",
    "mall",
    "mellohi",
    "otherside",
    "pigstep",
    "precipice",
    "relic",
    "stal",
    "strad",
    "tears",
    "wait",
    "ward",
];

/// 音乐唱片物品名 → `jukebox_song` 注册表 ID（仅 `JUKEBOX_PLAYABLE` 组件持有的原版唱片）。
pub fn music_disc_song_id(item_name: &str) -> Option<i32> {
    let song = item_name.strip_prefix("minecraft:music_disc_")?;
    JUKEBOX_SONGS
        .iter()
        .position(|&name| name == song)
        .map(|id| id as i32)
}

fn record_to_nbt(stack: &ItemStack, registry: &Registry) -> Tag {
    let name = registry
        .item(stack.item)
        .map(|info| info.name)
        .unwrap_or("minecraft:air");
    Tag::Compound(Arc::new(HashMap::from([
        ("id".to_string(), Tag::String(Arc::from(name))),
        ("count".to_string(), Tag::Int(stack.count.max(1))),
        ("ItemId".to_string(), Tag::Int(stack.item as i32)),
    ])))
}

fn record_from_nbt(entity: &BlockEntity, registry: &Registry) -> Option<ItemStack> {
    let Tag::Compound(map) = &entity.nbt else {
        return None;
    };
    let Tag::Compound(record) = map.get("RecordItem")? else {
        return None;
    };
    let count = record
        .get("count")
        .or_else(|| record.get("Count"))
        .and_then(|tag| match tag {
            Tag::Int(v) => Some(*v),
            Tag::Byte(v) => Some(i32::from(*v)),
            Tag::Short(v) => Some(i32::from(*v)),
            _ => None,
        })
        .unwrap_or(1)
        .max(1);
    let item_id = match record.get("ItemId") {
        Some(Tag::Int(v)) if *v >= 0 => Some(*v as u32),
        _ => match record.get("id") {
            Some(Tag::String(name)) => registry.item_id(name),
            _ => None,
        },
    }?;
    Some(ItemStack::new(item_id, count))
}

fn jukebox_block_entity(
    x: i32,
    y: i32,
    z: i32,
    record: Option<&ItemStack>,
    registry: &Registry,
) -> BlockEntity {
    let mut map = HashMap::from([
        ("id".to_string(), Tag::String(Arc::from("minecraft:jukebox"))),
        ("x".to_string(), Tag::Int(x)),
        ("y".to_string(), Tag::Int(y)),
        ("z".to_string(), Tag::Int(z)),
        ("BlockEntityType".to_string(), Tag::Int(TYPE_JUKEBOX)),
    ]);
    if let Some(stack) = record
        && !stack.is_empty()
    {
        map.insert("RecordItem".into(), record_to_nbt(stack, registry));
    }
    BlockEntity {
        x,
        y,
        z,
        id: "minecraft:jukebox",
        entity_type: TYPE_JUKEBOX,
        nbt: Tag::Compound(Arc::new(map)),
    }
}

impl PlayWorld {
    /// 26.4.1 `JukeboxBlock.useItemOn` / `useWithoutItem`。
    /// 非唱片机或空唱片机手持非唱片时返回 `None`，交还常规方块交互/放置路径。
    pub(super) fn handle_jukebox_use_item_on(
        &self,
        uuid: &Uuid,
        dimension: &str,
        pos: (i32, i32, i32),
        hand: &str,
        sequence: i32,
    ) -> Option<ReplyFrames> {
        let (x, y, z) = pos;
        let state = self.get_block_in(dimension, x, y, z)?;
        let name = self.registry.block_state_name(state)?;
        let (base, props) = crate::redstone::parse_state_name(name);
        if base != "minecraft:jukebox" || !props.contains_key("has_record") {
            return None;
        }
        let has_record = props.get("has_record").copied() == Some("true");
        let (held, creative) = {
            let players = self.players.lock_shard(uuid);
            let session = players.get(uuid)?;
            let stack = if hand == "off_hand" {
                session.inventory.get(45)
            } else {
                session.inventory.selected_stack()
            };
            (stack, session.game_mode == GameMode::Creative)
        };
        // `useItemOn`：有唱片时返回 TRY_WITH_EMPTY_HAND，客户端以空手重发右键触发弹出；
        // 服务端直接合并为一次弹出（不继续放置手持方块）。
        if has_record {
            return Some(self.eject_jukebox_record(uuid, dimension, pos, name, sequence));
        }
        let held_name = self
            .registry
            .item(held.item)
            .map(|info| info.name)
            .unwrap_or("");
        let song_id = music_disc_song_id(held_name)?;
        Some(self.insert_jukebox_record(
            uuid,
            dimension,
            pos,
            name,
            &held,
            song_id,
            creative,
            sequence,
        ))
    }

    fn insert_jukebox_record(
        &self,
        uuid: &Uuid,
        dimension: &str,
        pos: (i32, i32, i32),
        name: &str,
        stack: &ItemStack,
        song_id: i32,
        creative: bool,
        sequence: i32,
    ) -> ReplyFrames {
        let (x, y, z) = pos;
        let mut out = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        let Some(next_state) = crate::redstone::set_bool_prop(self.registry, name, "has_record", true)
        else {
            return vec![(
                PACKET_BLOCK_CHANGED_ACK,
                block_changed_ack_payload(sequence),
            )];
        };
        let _ = self.set_block_in(dimension, x, y, z, next_state);
        let block_frame = (PACKET_BLOCK_UPDATE, block_update_payload(pos, next_state));
        let event_frame = crate::sound::jukebox_play_frame(pos, song_id);
        out.push(block_frame.clone());
        out.push(event_frame.clone());
        broadcast.push(block_frame);
        broadcast.push(event_frame);
        let entity = jukebox_block_entity(x, y, z, Some(stack), self.registry);
        let be_frames = self.set_block_entity(dimension, entity);
        out.extend(be_frames.iter().cloned());
        broadcast.extend(be_frames);
        if !creative {
            let slot_frame = {
                let mut players = self.players.lock_shard(uuid);
                if let Some(session) = players.get_mut(uuid) {
                    session.inventory.consume_selected(1);
                    let index = session.inventory.selected_index();
                    let current = session.inventory.get(index);
                    Some((
                        PACKET_CONTAINER_SET_SLOT,
                        container_set_slot_payload(inventory_to_menu_slot(index), &current),
                    ))
                } else {
                    None
                }
            };
            if let Some(frame) = slot_frame {
                out.push(frame);
            }
        }
        self.broadcast_except_in(uuid, Some(dimension), &broadcast);
        self.propagate_redstone_now();
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        out
    }

    fn eject_jukebox_record(
        &self,
        uuid: &Uuid,
        dimension: &str,
        pos: (i32, i32, i32),
        name: &str,
        sequence: i32,
    ) -> ReplyFrames {
        let (x, y, z) = pos;
        let record = self
            .block_entity(dimension, x, y, z)
            .and_then(|entity| record_from_nbt(&entity, self.registry));
        let mut out = ReplyFrames::new();
        let mut broadcast = ReplyFrames::new();
        if let Some(next_state) = crate::redstone::set_bool_prop(self.registry, name, "has_record", false)
        {
            let _ = self.set_block_in(dimension, x, y, z, next_state);
            let block_frame = (PACKET_BLOCK_UPDATE, block_update_payload(pos, next_state));
            out.push(block_frame.clone());
            broadcast.push(block_frame);
        }
        let event_frame = crate::sound::jukebox_stop_frame(pos);
        out.push(event_frame.clone());
        broadcast.push(event_frame);
        let entity = jukebox_block_entity(x, y, z, None, self.registry);
        let be_frames = self.set_block_entity(dimension, entity);
        out.extend(be_frames.iter().cloned());
        broadcast.extend(be_frames);
        // 26.4.1 JukeboxBlockEntity.popOutTheItem：唱片从方块顶部 (0.5, 1.01, 0.5) 弹出。
        if let Some(stack) = record {
            let entity_id = self.dropped_items.allocate_id();
            let drop = drops::DroppedItem {
                entity_id,
                uuid: DropStore::stable_uuid(entity_id),
                dimension: dimension.to_string(),
                stack,
                x: f64::from(x) + 0.5,
                y: f64::from(y) + 1.01,
                z: f64::from(z) + 0.5,
                age_ticks: 0,
                on_ground: false,
                motion: (0.0, 0.05, 0.0),
            };
            let spawn = drop.spawn_frames();
            out.extend(spawn.iter().cloned());
            broadcast.extend(spawn);
            self.dropped_items.insert(drop);
        }
        self.broadcast_except_in(uuid, Some(dimension), &broadcast);
        self.propagate_redstone_now();
        out.push((
            PACKET_BLOCK_CHANGED_ACK,
            block_changed_ack_payload(sequence),
        ));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_music_discs_map_to_jukebox_song_registry_ids() {
        assert_eq!(music_disc_song_id("minecraft:music_disc_11"), Some(0));
        assert_eq!(music_disc_song_id("minecraft:music_disc_13"), Some(1));
        assert_eq!(music_disc_song_id("minecraft:music_disc_5"), Some(2));
        assert_eq!(music_disc_song_id("minecraft:music_disc_cat"), Some(5));
        assert_eq!(music_disc_song_id("minecraft:music_disc_pigstep"), Some(15));
        assert_eq!(music_disc_song_id("minecraft:music_disc_tears"), Some(20));
        assert_eq!(music_disc_song_id("minecraft:music_disc_ward"), Some(22));
        assert_eq!(music_disc_song_id("minecraft:stone"), None);
        assert_eq!(JUKEBOX_SONGS.len(), 23);
        assert_eq!(TYPE_JUKEBOX, 4);
        assert_eq!(crate::sound::EVENT_JUKEBOX_PLAY, 1010);
        assert_eq!(crate::sound::EVENT_JUKEBOX_STOP_PLAY, 1011);
    }
}
