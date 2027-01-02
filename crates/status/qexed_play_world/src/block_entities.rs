//! 779（26.4.1）方块实体状态与 NBT 往返：chest / furnace / sign / barrel。
//!
//! 存档侧遵循 Anvil `block_entities` 列表格式（每项含 `id`/`x`/`y`/`z` 及原版字段
//! `Items`/`BurnTime`/`CookTime`/`BurnTimeTotal`/`CookTimeTotal`/`CustomName`/`Text1..4`），
//! 与 `qexed_world::region` 的 `.mca` 读写直接兼容。
//!
//! 网络侧提供 779 `minecraft:block_entity_data`（包 ID 7）与
//! `ClientboundLevelChunkPacketData.blockEntitiesData` 段编码；线格式参考
//! `protocol_26.1.json` 与 v4 `chunk_nbt`：
//! - `block_entity_data`：`i64 BE BlockPos` + `VarInt type` + `Optional<CompoundTag>`；
//! - 区块段：`VarInt count` + 每项 `u8 packedXZ` + `i16 BE y` + `VarInt type` + `Optional<CompoundTag>`。

use std::collections::HashMap;
use std::sync::Arc;

use qexed_nbt::{ListHeader, Tag, tag_id};
use qexed_packet::net_types::{OptionalNbt, Position, VarInt};
use qexed_packet::{PacketCodec as _, PacketWriter};

use crate::beacon::BeaconState;
use crate::brewing::BrewingState;
use crate::furnace::{COOK_TIME_TICKS, FurnaceState};
use crate::player::{ItemStack, MAX_STACK};
use crate::registry::Registry;

pub const PACKET_BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";

/// 26.4.1 `BuiltInRegistries.BLOCK_ENTITY_TYPE` 官方 ID（取自 `official/26.4.1.json`）。
pub const TYPE_FURNACE: i32 = 0;
pub const TYPE_CHEST: i32 = 1;
pub const TYPE_TRAPPED_CHEST: i32 = 2;
pub const TYPE_ENDER_CHEST: i32 = 3;
pub const TYPE_DISPENSER: i32 = 5;
pub const TYPE_DROPPER: i32 = 6;
pub const TYPE_SIGN: i32 = 7;
pub const TYPE_HANGING_SIGN: i32 = 8;
pub const TYPE_BREWING_STAND: i32 = 12;
pub const TYPE_BEACON: i32 = 15;
pub const TYPE_SHULKER_BOX: i32 = 24;
pub const TYPE_BARREL: i32 = 26;
pub const TYPE_SMOKER: i32 = 27;
pub const TYPE_BLAST_FURNACE: i32 = 28;
pub const TYPE_HOPPER: i32 = 18;

/// 单个方块实体：`nbt` 始终保存完整存档 compound（含 `id`/`x`/`y`/`z`）。
#[derive(Debug, Clone, PartialEq)]
pub struct BlockEntity {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub id: &'static str,
    pub entity_type: i32,
    pub nbt: Tag,
}

impl BlockEntity {
    /// 从 Anvil `block_entities` 列表项解析；缺坐标或未知方块实体类型返回 `None`。
    pub fn from_nbt(tag: &Tag) -> Option<Self> {
        let Tag::Compound(map) = tag else {
            return None;
        };
        let id = match map.get("id") {
            Some(Tag::String(s)) => s.as_ref(),
            _ => return None,
        };
        let (canonical, entity_type) = block_entity_type_for_id(id)?;
        let x = int_field(map, "x")?;
        let y = int_field(map, "y")?;
        let z = int_field(map, "z")?;
        let mut nbt = map.as_ref().clone();
        nbt.insert("id".into(), Tag::String(Arc::from(canonical)));
        Some(Self {
            x,
            y,
            z,
            id: canonical,
            entity_type,
            nbt: Tag::Compound(Arc::new(nbt)),
        })
    }

    /// 存档 NBT（包含 `id`/`x`/`y`/`z` 与全部自定义字段）。
    pub fn to_nbt(&self) -> Tag {
        let Tag::Compound(map) = &self.nbt else {
            return compound(vec![
                ("id", Tag::String(Arc::from(self.id))),
                ("x", Tag::Int(self.x)),
                ("y", Tag::Int(self.y)),
                ("z", Tag::Int(self.z)),
            ]);
        };
        let mut map = map.as_ref().clone();
        map.insert("id".into(), Tag::String(Arc::from(self.id)));
        map.insert("x".into(), Tag::Int(self.x));
        map.insert("y".into(), Tag::Int(self.y));
        map.insert("z".into(), Tag::Int(self.z));
        Tag::Compound(Arc::new(map))
    }

    /// 客户端更新 NBT（去掉 `id`/`x`/`y`/`z`）。
    pub fn update_nbt(&self) -> Tag {
        let full = self.to_nbt();
        if let Tag::Compound(map) = full {
            let mut map = map.as_ref().clone();
            for key in ["id", "x", "y", "z"] {
                map.remove(key);
            }
            Tag::Compound(Arc::new(map))
        } else {
            compound(Vec::new())
        }
    }

    pub fn chest(x: i32, y: i32, z: i32, size: usize, custom_name: Option<&str>) -> Self {
        Self::container(x, y, z, "minecraft:chest", TYPE_CHEST, size, custom_name)
    }

    pub fn barrel(x: i32, y: i32, z: i32, custom_name: Option<&str>) -> Self {
        Self::container(x, y, z, "minecraft:barrel", TYPE_BARREL, 27, custom_name)
    }

    pub fn brewing(x: i32, y: i32, z: i32) -> Self {
        Self::container(
            x,
            y,
            z,
            "minecraft:brewing_stand",
            TYPE_BREWING_STAND,
            5,
            None,
        )
    }

    pub fn beacon(x: i32, y: i32, z: i32) -> Self {
        Self::container(x, y, z, "minecraft:beacon", TYPE_BEACON, 1, None)
    }

    pub fn furnace(x: i32, y: i32, z: i32, custom_name: Option<&str>) -> Self {
        let mut entity = Self::container(
            x,
            y,
            z,
            "minecraft:furnace",
            TYPE_FURNACE,
            3,
            custom_name,
        );
        entity.set_furnace_state(&FurnaceState::default(), Registry::get());
        entity
    }

    pub fn sign(x: i32, y: i32, z: i32) -> Self {
        let mut map = base_fields(x, y, z, "minecraft:sign", TYPE_SIGN);
        let lines = empty_lines();
        write_sign_lines(&mut map, &lines);
        Self {
            x,
            y,
            z,
            id: "minecraft:sign",
            entity_type: TYPE_SIGN,
            nbt: Tag::Compound(Arc::new(map)),
        }
    }

    fn container(
        x: i32,
        y: i32,
        z: i32,
        id: &'static str,
        entity_type: i32,
        size: usize,
        custom_name: Option<&str>,
    ) -> Self {
        let mut map = base_fields(x, y, z, id, entity_type);
        map.insert("Items".into(), item_list(Vec::new()));
        if let Some(name) = custom_name {
            map.insert("CustomName".into(), Tag::String(Arc::from(name)));
        }
        if size > 0 {
            map.insert("container_size".into(), Tag::Int(size as i32));
        }
        Self {
            x,
            y,
            z,
            id,
            entity_type,
            nbt: Tag::Compound(Arc::new(map)),
        }
    }

    /// 根据方块状态名（如 `minecraft:chest[facing=north,...]`）构造默认方块实体。
    pub fn for_block_state(x: i32, y: i32, z: i32, state_name: &str) -> Option<Self> {
        let base = state_name.split('[').next().unwrap_or(state_name);
        let short = base.strip_prefix("minecraft:").unwrap_or(base);
        match short {
            "chest" => Some(Self::chest(x, y, z, 27, None)),
            "trapped_chest" => Some(Self::container(
                x,
                y,
                z,
                "minecraft:trapped_chest",
                TYPE_TRAPPED_CHEST,
                27,
                None,
            )),
            "ender_chest" => Some(Self::container(
                x,
                y,
                z,
                "minecraft:ender_chest",
                TYPE_ENDER_CHEST,
                27,
                None,
            )),
            "barrel" => Some(Self::barrel(x, y, z, None)),
            "furnace" => Some(Self::furnace(x, y, z, None)),
            "blast_furnace" => Some(Self::container(
                x,
                y,
                z,
                "minecraft:blast_furnace",
                TYPE_BLAST_FURNACE,
                3,
                None,
            )),
            "smoker" => Some(Self::container(
                x,
                y,
                z,
                "minecraft:smoker",
                TYPE_SMOKER,
                3,
                None,
            )),
            "hopper" => Some(Self::container(
                x,
                y,
                z,
                "minecraft:hopper",
                TYPE_HOPPER,
                5,
                None,
            )),
            "brewing_stand" => Some(Self::brewing(x, y, z)),
            "beacon" => Some(Self::beacon(x, y, z)),
            "shulker_box" => Some(Self::container(
                x,
                y,
                z,
                "minecraft:shulker_box",
                TYPE_SHULKER_BOX,
                27,
                None,
            )),
            s if s.ends_with("_sign") || s == "sign" => Some(Self::sign(x, y, z)),
            s if s.ends_with("_hanging_sign") => {
                let mut entity = Self::sign(x, y, z);
                entity.id = "minecraft:hanging_sign";
                entity.entity_type = TYPE_HANGING_SIGN;
                entity.nbt = Tag::Compound(Arc::new(base_fields(
                    x,
                    y,
                    z,
                    "minecraft:hanging_sign",
                    TYPE_HANGING_SIGN,
                )));
                let mut map = match &entity.nbt {
                    Tag::Compound(m) => m.as_ref().clone(),
                    _ => HashMap::new(),
                };
                write_sign_lines(&mut map, &empty_lines());
                entity.nbt = Tag::Compound(Arc::new(map));
                Some(entity)
            }
            _ => None,
        }
    }

    pub fn custom_name(&self) -> Option<String> {
        match &self.nbt {
            Tag::Compound(map) => match map.get("CustomName") {
                Some(Tag::String(s)) => Some(s.to_string()),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn set_custom_name(&mut self, name: Option<&str>) {
        let Tag::Compound(map) = &self.nbt else {
            return;
        };
        let mut map = map.as_ref().clone();
        match name {
            Some(name) => {
                map.insert("CustomName".into(), Tag::String(Arc::from(name)));
            }
            None => {
                map.remove("CustomName");
            }
        }
        self.nbt = Tag::Compound(Arc::new(map));
    }

    /// 按 `Slot` 序号返回容器内容；缺失槽补空栈。
    pub fn items(&self, registry: &Registry) -> Vec<ItemStack> {
        let size = self.container_size();
        let mut out = vec![ItemStack::empty(); size];
        let Tag::Compound(map) = &self.nbt else {
            return out;
        };
        let Some(Tag::List(_, entries)) = map.get("Items") else {
            return out;
        };
        for entry in entries.iter() {
            if let Some((slot, stack)) = item_from_nbt(entry, registry)
                && (slot as usize) < out.len()
            {
                out[slot as usize] = stack;
            }
        }
        out
    }

    /// 漏斗传输冷却（`TransferCooldown`，0 表示可立即传输）。
    pub fn hopper_cooldown(&self) -> i32 {
        match &self.nbt {
            Tag::Compound(map) => match map.get("TransferCooldown") {
                Some(Tag::Int(value)) => *value,
                _ => 0,
            },
            _ => 0,
        }
    }

    /// 设置漏斗传输冷却（`TransferCooldown`，写入 Anvil NBT）。
    pub fn set_hopper_cooldown(&mut self, cooldown: i32) {
        let Tag::Compound(map) = &self.nbt else {
            return;
        };
        let mut map = map.as_ref().clone();
        map.insert("TransferCooldown".into(), Tag::Int(cooldown.max(0)));
        self.nbt = Tag::Compound(Arc::new(map));
    }

    /// 以给定槽位列表替换 `Items` NBT。
    pub fn set_items(&mut self, items: &[ItemStack], registry: &Registry) {
        let Tag::Compound(map) = &self.nbt else {
            return;
        };
        let mut map = map.as_ref().clone();
        let entries: Vec<Tag> = items
            .iter()
            .enumerate()
            .filter(|(_, stack)| !stack.is_empty())
            .map(|(slot, stack)| item_to_nbt(stack, slot as i32, registry))
            .collect();
        map.insert("Items".into(), item_list(entries));
        self.nbt = Tag::Compound(Arc::new(map));
    }

    pub fn container_size(&self) -> usize {
        match self.entity_type {
            TYPE_FURNACE | TYPE_BLAST_FURNACE | TYPE_SMOKER => 3,
            TYPE_HOPPER | TYPE_BREWING_STAND => 5,
            _ => {
                if let Tag::Compound(map) = &self.nbt
                    && let Some(Tag::Int(size)) = map.get("container_size")
                {
                    return (*size).clamp(0, 54) as usize;
                }
                27
            }
        }
    }

    /// 读取熔炉槽位与燃烧/熔炼计时。
    pub fn furnace_state(&self, registry: &Registry) -> FurnaceState {
        let items = self.items(registry);
        let mut state = FurnaceState {
            input: items.first().cloned().unwrap_or_else(ItemStack::empty),
            fuel: items.get(1).cloned().unwrap_or_else(ItemStack::empty),
            output: items.get(2).cloned().unwrap_or_else(ItemStack::empty),
            cook_time_total: COOK_TIME_TICKS,
            ..FurnaceState::default()
        };
        let Tag::Compound(map) = &self.nbt else {
            return state;
        };
        state.burn_time = short_or_int(map, "BurnTime").unwrap_or(0).max(0);
        state.burn_time_total = short_or_int(map, "BurnTimeTotal").unwrap_or(0).max(0);
        state.cook_time = short_or_int(map, "CookTime").unwrap_or(0).max(0);
        state.cook_time_total = short_or_int(map, "CookTimeTotal")
            .unwrap_or(COOK_TIME_TICKS)
            .max(1);
        state
    }

    /// 将熔炉槽位与计时写回 NBT（兼容原版 `BurnTime`/`CookTime` short 字段）。
    pub fn set_furnace_state(&mut self, state: &FurnaceState, registry: &Registry) {
        self.set_items(&state.content_slots(), registry);
        let Tag::Compound(map) = &self.nbt else {
            return;
        };
        let mut map = map.as_ref().clone();
        map.insert("BurnTime".into(), Tag::Short(state.burn_time.clamp(0, i16::MAX as i32) as i16));
        map.insert(
            "BurnTimeTotal".into(),
            Tag::Short(state.burn_time_total.clamp(0, i16::MAX as i32) as i16),
        );
        map.insert("CookTime".into(), Tag::Short(state.cook_time.clamp(0, i16::MAX as i32) as i16));
        map.insert(
            "CookTimeTotal".into(),
            Tag::Short(state.cook_time_total.clamp(0, i16::MAX as i32) as i16),
        );
        self.nbt = Tag::Compound(Arc::new(map));
    }

    /// 读取酿造台槽位与酿造/燃料计时（槽位 0..2 药水瓶、3 原料、4 燃料）。
    pub fn brewing_state(&self, registry: &Registry) -> BrewingState {
        let items = self.items(registry);
        let mut state = BrewingState {
            bottles: [
                items.first().cloned().unwrap_or_else(ItemStack::empty),
                items.get(1).cloned().unwrap_or_else(ItemStack::empty),
                items.get(2).cloned().unwrap_or_else(ItemStack::empty),
            ],
            ingredient: items.get(3).cloned().unwrap_or_else(ItemStack::empty),
            fuel: items.get(4).cloned().unwrap_or_else(ItemStack::empty),
            ..BrewingState::default()
        };
        if let Tag::Compound(map) = &self.nbt {
            state.brew_time = short_or_int(map, "BrewTime").unwrap_or(0).max(0);
            state.fuel_power = short_or_int(map, "Fuel").unwrap_or(0).max(0);
        }
        state
    }

    /// 写回酿造台槽位与计时（`BrewTime`/`Fuel`）。
    pub fn set_brewing_state(&mut self, state: &BrewingState, registry: &Registry) {
        self.set_items(&state.content_slots(), registry);
        let Tag::Compound(map) = &self.nbt else {
            return;
        };
        let mut map = map.as_ref().clone();
        map.insert(
            "BrewTime".into(),
            Tag::Int(state.brew_time.clamp(0, i16::MAX as i32)),
        );
        map.insert("Fuel".into(), Tag::Int(state.fuel_power.max(0)));
        self.nbt = Tag::Compound(Arc::new(map));
    }

    /// 读取信标状态（`Levels` / `Primary` / `Secondary`）。
    pub fn beacon_state(&self) -> BeaconState {
        let Tag::Compound(map) = &self.nbt else {
            return BeaconState::default();
        };
        let int = |key: &str| match map.get(key) {
            Some(Tag::Int(value)) => Some(*value),
            Some(Tag::Short(value)) => Some(*value as i32),
            _ => None,
        };
        BeaconState {
            levels: int("Levels").unwrap_or(0).max(0),
            primary: int("Primary").filter(|id| *id >= 0),
            secondary: int("Secondary").filter(|id| *id >= 0),
        }
    }

    /// 写回信标状态与支付槽。
    pub fn set_beacon_state(&mut self, state: &BeaconState, payment: &ItemStack, registry: &Registry) {
        self.set_items(std::slice::from_ref(payment), registry);
        let Tag::Compound(map) = &self.nbt else {
            return;
        };
        let mut map = map.as_ref().clone();
        map.insert("Levels".into(), Tag::Int(state.levels.max(0)));
        match state.primary {
            Some(id) => {
                map.insert("Primary".into(), Tag::Int(id));
            }
            None => {
                map.remove("Primary");
            }
        }
        match state.secondary {
            Some(id) => {
                map.insert("Secondary".into(), Tag::Int(id));
            }
            None => {
                map.remove("Secondary");
            }
        }
        self.nbt = Tag::Compound(Arc::new(map));
    }

    pub fn sign_lines(&self) -> [String; 4] {
        let Tag::Compound(map) = &self.nbt else {
            return empty_lines();
        };
        let mut lines = empty_lines();
        for (i, line) in lines.iter_mut().enumerate() {
            let key = format!("Text{}", i + 1);
            if let Some(Tag::String(text)) = map.get(&key) {
                *line = text.to_string();
            }
        }
        if let Some(Tag::Compound(front)) = map.get("front_text")
            && let Some(Tag::List(_, messages)) = front.get("messages")
        {
            for (i, line) in lines.iter_mut().enumerate() {
                if let Some(Tag::String(text)) = messages.get(i) {
                    *line = sign_text_from_json(text);
                }
            }
        }
        lines
    }

    pub fn set_sign_lines(&mut self, lines: [String; 4]) {
        let Tag::Compound(map) = &self.nbt else {
            return;
        };
        let mut map = map.as_ref().clone();
        write_sign_lines(&mut map, &lines);
        self.nbt = Tag::Compound(Arc::new(map));
    }

    /// 779 `minecraft:block_entity_data` 有效负载。
    pub fn packet_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(24);
        let mut writer = PacketWriter::new(&mut out);
        let _ = Position { x: self.x, y: self.y, z: self.z }.serialize(&mut writer);
        let _ = VarInt(self.entity_type).serialize(&mut writer);
        let _ = OptionalNbt(Some(self.update_nbt())).serialize(&mut writer);
        out
    }

    /// 区块 `blockEntitiesData` 单条记录：`packedXZ + y + type + Optional<NBT>`。
    pub fn chunk_entry_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(20);
        let packed_xz = (((self.x.rem_euclid(16) as u8) & 0x0f) << 4)
            | ((self.z.rem_euclid(16) as u8) & 0x0f);
        out.push(packed_xz);
        let mut writer = PacketWriter::new(&mut out);
        let _ = (self.y as i16).serialize(&mut writer);
        let _ = VarInt(self.entity_type).serialize(&mut writer);
        let _ = OptionalNbt(Some(self.update_nbt())).serialize(&mut writer);
        out
    }
}

/// 返回 `block_entities` 段的完整 VarInt 计数 + 条目字节。
pub fn block_entities_chunk_payload(entities: &[BlockEntity]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut writer = PacketWriter::new(&mut out);
        let _ = VarInt(entities.len() as i32).serialize(&mut writer);
    }
    for entity in entities {
        out.extend_from_slice(&entity.chunk_entry_payload());
    }
    out
}

/// 构造一条 `minecraft:block_entity_data` 帧。
pub fn block_entity_data_frame(entity: &BlockEntity) -> (&'static str, Vec<u8>) {
    (PACKET_BLOCK_ENTITY_DATA, entity.packet_payload())
}

/// 方块实体 ID → `(规范 id, 26.4.1 注册表 ID)`。
pub fn block_entity_type_for_id(id: &str) -> Option<(&'static str, i32)> {
    let short = id.strip_prefix("minecraft:").unwrap_or(id);
    match short {
        "furnace" => Some(("minecraft:furnace", TYPE_FURNACE)),
        "chest" => Some(("minecraft:chest", TYPE_CHEST)),
        "trapped_chest" => Some(("minecraft:trapped_chest", TYPE_TRAPPED_CHEST)),
        "ender_chest" => Some(("minecraft:ender_chest", TYPE_ENDER_CHEST)),
        "dispenser" => Some(("minecraft:dispenser", TYPE_DISPENSER)),
        "dropper" => Some(("minecraft:dropper", TYPE_DROPPER)),
        "sign" => Some(("minecraft:sign", TYPE_SIGN)),
        "hanging_sign" => Some(("minecraft:hanging_sign", TYPE_HANGING_SIGN)),
        "shulker_box" => Some(("minecraft:shulker_box", TYPE_SHULKER_BOX)),
        "barrel" => Some(("minecraft:barrel", TYPE_BARREL)),
        "smoker" => Some(("minecraft:smoker", TYPE_SMOKER)),
        "blast_furnace" => Some(("minecraft:blast_furnace", TYPE_BLAST_FURNACE)),
        "hopper" => Some(("minecraft:hopper", TYPE_HOPPER)),
        "brewing_stand" => Some(("minecraft:brewing_stand", TYPE_BREWING_STAND)),
        "beacon" => Some(("minecraft:beacon", TYPE_BEACON)),
        _ => None,
    }
}

fn base_fields(x: i32, y: i32, z: i32, id: &'static str, entity_type: i32) -> HashMap<String, Tag> {
    HashMap::from([
        ("id".to_string(), Tag::String(Arc::from(id))),
        ("x".to_string(), Tag::Int(x)),
        ("y".to_string(), Tag::Int(y)),
        ("z".to_string(), Tag::Int(z)),
        ("BlockEntityType".to_string(), Tag::Int(entity_type)),
    ])
}

fn compound(entries: Vec<(&str, Tag)>) -> Tag {
    Tag::Compound(Arc::new(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    ))
}

fn item_list(entries: Vec<Tag>) -> Tag {
    Tag::List(
        ListHeader {
            tag_id: tag_id::COMPOUND,
            length: entries.len() as i32,
        },
        Arc::from(entries),
    )
}

fn int_field(map: &HashMap<String, Tag>, key: &str) -> Option<i32> {
    match map.get(key) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Short(v)) => Some(*v as i32),
        Some(Tag::Byte(v)) => Some(*v as i32),
        _ => None,
    }
}

fn short_or_int(map: &HashMap<String, Tag>, key: &str) -> Option<i32> {
    match map.get(key) {
        Some(Tag::Short(v)) => Some(*v as i32),
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Byte(v)) => Some(*v as i32),
        _ => None,
    }
}

fn empty_lines() -> [String; 4] {
    std::array::from_fn(|_| String::new())
}

fn write_sign_lines(map: &mut HashMap<String, Tag>, lines: &[String; 4]) {
    for (i, line) in lines.iter().enumerate() {
        map.insert(format!("Text{}", i + 1), Tag::String(Arc::from(line.as_str())));
    }
    let messages: Vec<Tag> = lines
        .iter()
        .map(|line| {
            let json = serde_json::to_string(line.as_str()).unwrap_or_else(|_| "\"\"".into());
            Tag::String(Arc::from(json))
        })
        .collect();
    map.insert(
        "front_text".into(),
        compound(vec![(
            "messages",
            Tag::List(
                ListHeader {
                    tag_id: tag_id::STRING,
                    length: messages.len() as i32,
                },
                Arc::from(messages),
            ),
        )]),
    );
}

fn sign_text_from_json(text: &str) -> String {
    serde_json::from_str::<String>(text).unwrap_or_else(|_| text.to_string())
}

/// 将物品栈编码为 Anvil `Items` 列表项（兼容 1.20.5 `id`/`count` 与旧版 `id`/`Count`）。
pub fn item_to_nbt(stack: &ItemStack, slot: i32, registry: &Registry) -> Tag {
    let mut entries: Vec<(&str, Tag)> = vec![
        ("Slot", Tag::Byte(slot.clamp(0, i8::MAX as i32) as i8)),
        ("Count", Tag::Byte(stack.count.clamp(0, i8::MAX as i32) as i8)),
        ("count", Tag::Int(stack.count)),
        (
            "id",
            Tag::String(Arc::from(
                registry
                    .item(stack.item)
                    .map(|info| info.name)
                    .unwrap_or("minecraft:air"),
            )),
        ),
        ("ItemId", Tag::Int(stack.item as i32)),
    ];
    if !stack.name.is_empty() {
        entries.push(("Name", Tag::String(Arc::from(stack.name.as_str()))));
    }
    if !stack.lore.is_empty() {
        entries.push((
            "Lore",
            Tag::List(
                ListHeader {
                    tag_id: tag_id::STRING,
                    length: stack.lore.len() as i32,
                },
                Arc::from(
                    stack
                        .lore
                        .iter()
                        .map(|line| Tag::String(Arc::from(line.as_str())))
                        .collect::<Vec<_>>(),
                ),
            ),
        ));
    }
    if let Some(cmd) = stack.custom_model_data {
        entries.push(("CustomModelData", Tag::Int(cmd)));
    }
    if let Some(damage) = stack.damage {
        entries.push(("Damage", Tag::Int(damage)));
    }
    if let Some(potion) = &stack.potion {
        entries.push((
            "Potion",
            Tag::String(Arc::from(format!("minecraft:{potion}"))),
        ));
    }
    compound(entries)
}

/// 从 Anvil `Items` 列表项读取 `(Slot, ItemStack)`。
pub fn item_from_nbt(tag: &Tag, registry: &Registry) -> Option<(i32, ItemStack)> {
    let Tag::Compound(map) = tag else {
        return None;
    };
    let slot = int_field(map, "Slot")?;
    let count = map
        .get("count")
        .or_else(|| map.get("Count"))
        .and_then(|tag| match tag {
            Tag::Int(v) => Some(*v),
            Tag::Byte(v) => Some(*v as i32),
            Tag::Short(v) => Some(*v as i32),
            _ => None,
        })?;
    let item_id = match map.get("id").or_else(|| map.get("Item")) {
        Some(Tag::String(name)) => registry.item_id(name.as_ref()),
        _ => None,
    }
    .or_else(|| match map.get("ItemId") {
        Some(Tag::Int(v)) => Some(*v as u32),
        _ => None,
    })
    .filter(|id| registry.item(*id).is_some());
    let item_id = item_id?;
    let mut stack = ItemStack::new(item_id, count.min(MAX_STACK));
    if let Some(Tag::String(name)) = map.get("Name").or_else(|| map.get("name")) {
        stack.name = name.to_string();
    }
    if let Some(Tag::List(_, lines)) = map.get("Lore").or_else(|| map.get("lore")) {
        stack.lore = lines
            .iter()
            .filter_map(|tag| match tag {
                Tag::String(s) => Some(s.to_string()),
                _ => None,
            })
            .collect();
    }
    if let Some(Tag::Int(v)) = map.get("CustomModelData") {
        stack.custom_model_data = Some(*v);
    }
    if let Some(Tag::Int(v)) = map.get("Damage").or_else(|| map.get("damage")) {
        stack.damage = Some(*v);
    }
    if let Some(Tag::String(potion)) = map.get("Potion") {
        stack.potion = Some(
            potion
                .strip_prefix("minecraft:")
                .unwrap_or(potion.as_ref())
                .to_string(),
        );
    }
    Some((slot, stack))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_entity_type_ids_match_779_registry() {
        assert_eq!(block_entity_type_for_id("minecraft:furnace"), Some(("minecraft:furnace", 0)));
        assert_eq!(block_entity_type_for_id("minecraft:chest"), Some(("minecraft:chest", 1)));
        assert_eq!(block_entity_type_for_id("minecraft:ender_chest"), Some(("minecraft:ender_chest", 3)));
        assert_eq!(block_entity_type_for_id("minecraft:dispenser"), Some(("minecraft:dispenser", 5)));
        assert_eq!(block_entity_type_for_id("minecraft:dropper"), Some(("minecraft:dropper", 6)));
        assert_eq!(block_entity_type_for_id("minecraft:sign"), Some(("minecraft:sign", 7)));
        assert_eq!(block_entity_type_for_id("minecraft:barrel"), Some(("minecraft:barrel", 26)));
        assert!(block_entity_type_for_id("minecraft:unknown").is_none());
        // 真实 `block_entity_data` 类型与存档 NBT 解析一致（26.4.1 ID 5/6）。
        for (id, entity_type) in [("minecraft:dispenser", 5), ("minecraft:dropper", 6)] {
            let nbt = compound(vec![
                ("id", Tag::String(Arc::from(id))),
                ("x", Tag::Int(8)),
                ("y", Tag::Int(64)),
                ("z", Tag::Int(8)),
                ("Items", item_list(Vec::new())),
            ]);
            let entity = BlockEntity::from_nbt(&nbt).expect("dispenser/dropper block entity");
            assert_eq!(entity.id, id);
            assert_eq!(entity.entity_type, entity_type);
            assert_eq!(entity.packet_payload()[8], entity_type as u8);
        }
    }
}
