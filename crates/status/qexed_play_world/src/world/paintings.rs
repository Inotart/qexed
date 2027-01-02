//! 协议 779（26.4.1）画 / 物品展示框 / 发光展示框 自包含放置与实体帧模块。
//!
//! **接线状态：本模块尚未接入 `PlayWorld`**，仅提供纯逻辑 API 与可注入实体表接口；
//! 主会话在并行 actor 收尾后按 `#[path = "paintings.rs"] pub mod paintings;` 挂载，
//! 并将 `place_hanging` / `spawn_frames` / `HangingEntityStore` 接入
//! `handle_use_item_on_for` / `entity_spawn_frames_in` / `handle_interact_for`。
//!
//! 依据 `joined-26.4.1.jar`：
//! - `net.minecraft.world.item.HangingEntityItem#useOn` / `ItemFrameItem#mayPlace`
//! - `net.minecraft.world.entity.decoration.painting.Painting#create` / `#calculateBoundingBox`
//! - `net.minecraft.world.entity.decoration.HangingEntity#getAddEntityPacket` /
//!   `#recreateFromPacket` / `#setDirection` / `#calculateSupportBox`
//! - `net.minecraft.world.entity.decoration.ItemFrame#setDirection` / `#createBoundingBox`
//! - `net.minecraft.network.protocol.game.ClientboundAddEntityPacket#write`
//! - `net.minecraft.network.syncher.EntityDataSerializers#registerSerializer` 顺序
//!
//! 与现有 `crate::codec::add_entity_payload` 的关键差异：该通用函数把 779
//! `ClientboundAddEntityPacket.data` 固定写为 `0`，而 `HangingEntity` 的 `data`
//! 是 `Direction.get3DDataValue()`（0..5）；写 0 会让客户端把画/展示框全部按
//! `DOWN` 朝向重建，且 `HangingEntity.setDirection` 要求水平方向从而抛异常。

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

/// 779 `ClientboundAddEntityPacket` 帧名。
pub const PACKET_ADD_ENTITY: &str = "minecraft:add_entity";
/// 779 `ClientboundSetEntityDataPacket` 帧名。
pub const PACKET_SET_ENTITY_DATA: &str = "minecraft:set_entity_data";
/// 779 `ClientboundRemoveEntitiesPacket` 帧名。
pub const PACKET_REMOVE_ENTITIES: &str = "minecraft:remove_entities";

/// `ServerboundUseItemOnPacket` 的 `KEEP` 朝向哨兵：保留玩家水平朝向并贴附点击格本身。
pub const FACING_KEEP: u8 = 255;
/// 26.4.1 世界最低方块 Y（`MIN_Y`），最高为 `MIN_Y + 384 - 1`。
pub const MIN_Y: i32 = -64;
pub const MAX_Y: i32 = 319;

/// 26.4.1 `EntityDataSerializers` 注册序号（见 `EntityDataSerializers.bootstrap()`）。
pub const ENTITY_DATA_SERIALIZER_BYTE: i32 = 0;
pub const ENTITY_DATA_SERIALIZER_INT: i32 = 1;
pub const ENTITY_DATA_SERIALIZER_ITEM_STACK: i32 = 7;
pub const ENTITY_DATA_SERIALIZER_DIRECTION: i32 = 12;
pub const ENTITY_DATA_SERIALIZER_PAINTING_VARIANT: i32 = 33;

/// 26.4.1 `SynchedEntityData.defineId` 分配槽位：
/// `Entity` 占 0..=7，`HangingEntity.DATA_DIRECTION` 为 8，
/// `Painting.DATA_PAINTING_VARIANT_ID` / `ItemFrame.DATA_ITEM` 为 9，
/// `ItemFrame.DATA_ROTATION` 为 10。
pub const ENTITY_DATA_INDEX_FLAGS: u8 = 0;
pub const ENTITY_DATA_INDEX_DIRECTION: u8 = 8;
pub const ENTITY_DATA_INDEX_PAINTING_VARIANT: u8 = 9;
pub const ENTITY_DATA_INDEX_FRAME_ITEM: u8 = 9;
pub const ENTITY_DATA_INDEX_FRAME_ROTATION: u8 = 10;

/// `Entity` 共享标志位 5 = invisible（index 0 BYTE 的 `0x20` 位）。
pub const SHARED_FLAG_INVISIBLE: u8 = 0x20;
/// `ItemFrame.NUM_ROTATIONS`：展示框内物品 8 档旋转（每档 45°）。
pub const ITEM_FRAME_ROTATIONS: u8 = 8;
/// `ByteBufCodecs.holder(PAINTING_VARIANT, ...)` 直接内联 holder 的哨兵 ID。
pub const PAINTING_VARIANT_DIRECT_HOLDER_ID: i32 = 0;

/// 26.4.1 `BuiltInRegistries.ENTITY_TYPE` ID（与 `data/779/entity_types.tsv` 一致）。
pub const ENTITY_TYPE_ID_PAINTING: i32 = 96;
pub const ENTITY_TYPE_ID_ITEM_FRAME: i32 = 76;
pub const ENTITY_TYPE_ID_GLOW_ITEM_FRAME: i32 = 62;

/// 26.4.1 `data/minecraft/painting_variant/*.json` 全部 51 个画布尺寸表；
/// 其中 `placeable = true` 的 47 项在 `data/minecraft/tags/painting_variant/placeable.json` 中
/// （`earth` / `fire` / `water` / `wind` 四个元素画布仅存在于注册表，不可由画物品随机放置）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaintingVariant {
    pub name: &'static str,
    pub width: u8,
    pub height: u8,
    pub placeable: bool,
}

impl PaintingVariant {
    pub const fn area(self) -> u16 {
        self.width as u16 * self.height as u16
    }
}

/// 完整 26.4.1 `painting_variant` 注册表（按名称排序）。
pub const PAINTING_VARIANTS: &[PaintingVariant] = &[
    PaintingVariant { name: "alban", width: 1, height: 1, placeable: true },
    PaintingVariant { name: "aztec", width: 1, height: 1, placeable: true },
    PaintingVariant { name: "aztec2", width: 1, height: 1, placeable: true },
    PaintingVariant { name: "backyard", width: 3, height: 4, placeable: true },
    PaintingVariant { name: "baroque", width: 2, height: 2, placeable: true },
    PaintingVariant { name: "bomb", width: 1, height: 1, placeable: true },
    PaintingVariant { name: "bouquet", width: 3, height: 3, placeable: true },
    PaintingVariant { name: "burning_skull", width: 4, height: 4, placeable: true },
    PaintingVariant { name: "bust", width: 2, height: 2, placeable: true },
    PaintingVariant { name: "cavebird", width: 3, height: 3, placeable: true },
    PaintingVariant { name: "changing", width: 4, height: 2, placeable: true },
    PaintingVariant { name: "cotan", width: 3, height: 3, placeable: true },
    PaintingVariant { name: "courbet", width: 2, height: 1, placeable: true },
    PaintingVariant { name: "creebet", width: 2, height: 1, placeable: true },
    PaintingVariant { name: "dennis", width: 3, height: 3, placeable: true },
    PaintingVariant { name: "donkey_kong", width: 4, height: 3, placeable: true },
    PaintingVariant { name: "earth", width: 2, height: 2, placeable: false },
    PaintingVariant { name: "endboss", width: 3, height: 3, placeable: true },
    PaintingVariant { name: "fern", width: 3, height: 3, placeable: true },
    PaintingVariant { name: "fighters", width: 4, height: 2, placeable: true },
    PaintingVariant { name: "finding", width: 4, height: 2, placeable: true },
    PaintingVariant { name: "fire", width: 2, height: 2, placeable: false },
    PaintingVariant { name: "graham", width: 1, height: 2, placeable: true },
    PaintingVariant { name: "humble", width: 2, height: 2, placeable: true },
    PaintingVariant { name: "kebab", width: 1, height: 1, placeable: true },
    PaintingVariant { name: "lowmist", width: 4, height: 2, placeable: true },
    PaintingVariant { name: "match", width: 2, height: 2, placeable: true },
    PaintingVariant { name: "meditative", width: 1, height: 1, placeable: true },
    PaintingVariant { name: "orb", width: 4, height: 4, placeable: true },
    PaintingVariant { name: "owlemons", width: 3, height: 3, placeable: true },
    PaintingVariant { name: "passage", width: 4, height: 2, placeable: true },
    PaintingVariant { name: "pigscene", width: 4, height: 4, placeable: true },
    PaintingVariant { name: "plant", width: 1, height: 1, placeable: true },
    PaintingVariant { name: "pointer", width: 4, height: 4, placeable: true },
    PaintingVariant { name: "pond", width: 3, height: 4, placeable: true },
    PaintingVariant { name: "pool", width: 2, height: 1, placeable: true },
    PaintingVariant { name: "prairie_ride", width: 1, height: 2, placeable: true },
    PaintingVariant { name: "sea", width: 2, height: 1, placeable: true },
    PaintingVariant { name: "skeleton", width: 4, height: 3, placeable: true },
    PaintingVariant { name: "skull_and_roses", width: 2, height: 2, placeable: true },
    PaintingVariant { name: "stage", width: 2, height: 2, placeable: true },
    PaintingVariant { name: "sunflowers", width: 3, height: 3, placeable: true },
    PaintingVariant { name: "sunset", width: 2, height: 1, placeable: true },
    PaintingVariant { name: "tides", width: 3, height: 3, placeable: true },
    PaintingVariant { name: "unpacked", width: 4, height: 4, placeable: true },
    PaintingVariant { name: "void", width: 2, height: 2, placeable: true },
    PaintingVariant { name: "wanderer", width: 1, height: 2, placeable: true },
    PaintingVariant { name: "wasteland", width: 1, height: 1, placeable: true },
    PaintingVariant { name: "water", width: 2, height: 2, placeable: false },
    PaintingVariant { name: "wind", width: 2, height: 2, placeable: false },
    PaintingVariant { name: "wither", width: 2, height: 2, placeable: true },
];

impl PaintingVariant {
    /// 按 `minecraft:xxx` 或 `xxx` 查找 26.4.1 画布变体。
    pub fn by_name(name: &str) -> Option<Self> {
        let short = name.strip_prefix("minecraft:").unwrap_or(name);
        PAINTING_VARIANTS.iter().copied().find(|v| v.name == short)
    }
}

/// 26.4.1 `Direction` 枚举顺序：`DOWN, UP, NORTH, SOUTH, WEST, EAST`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Facing {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}

impl Facing {
    pub const ALL: [Self; 6] = [
        Self::Down,
        Self::Up,
        Self::North,
        Self::South,
        Self::West,
        Self::East,
    ];
    pub const HORIZONTAL: [Self; 4] = [Self::North, Self::South, Self::West, Self::East];

    /// 从 `ServerboundUseItemOnPacket` 的朝向字节解析（不接受 `KEEP` / 越界值）。
    pub fn from_wire(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Down),
            1 => Some(Self::Up),
            2 => Some(Self::North),
            3 => Some(Self::South),
            4 => Some(Self::West),
            5 => Some(Self::East),
            _ => None,
        }
    }

    /// `Direction.get3DDataValue()`，即 `ClientboundAddEntityPacket.data`。
    pub const fn three_d(self) -> u8 {
        self as u8
    }

    /// `Direction.get2DDataValue()`；垂直朝向没有 2D 序号。
    pub const fn two_d(self) -> Option<u8> {
        match self {
            Self::South => Some(0),
            Self::West => Some(1),
            Self::North => Some(2),
            Self::East => Some(3),
            Self::Down | Self::Up => None,
        }
    }

    /// 26.4.1 `Direction.fromYRot(double)`：按玩家水平 yaw 取四面朝向。
    pub fn from_yaw(yaw_degrees: f32) -> Self {
        if !yaw_degrees.is_finite() {
            return Self::South;
        }
        let quadrant = ((f64::from(yaw_degrees) / 90.0 + 0.5).floor() as i32).rem_euclid(4);
        match quadrant {
            0 => Self::South,
            1 => Self::West,
            2 => Self::North,
            _ => Self::East,
        }
    }

    pub const fn is_horizontal(self) -> bool {
        matches!(self, Self::North | Self::South | Self::West | Self::East)
    }

    /// `Direction.getStepX/Y/Z()`。
    pub const fn normal(self) -> (i32, i32, i32) {
        match self {
            Self::Down => (0, -1, 0),
            Self::Up => (0, 1, 0),
            Self::North => (0, 0, -1),
            Self::South => (0, 0, 1),
            Self::West => (-1, 0, 0),
            Self::East => (1, 0, 0),
        }
    }

    /// `Direction.AxisDirection.getStep()`（UP=+1，DOWN=-1，水平=0）。
    pub const fn axis_step(self) -> i32 {
        match self {
            Self::Up => 1,
            Self::Down => -1,
            _ => 0,
        }
    }

    /// `ItemFrame.setDirection` 的 `xRot`：水平 0，垂直 `-90 * axisStep`。
    pub fn x_rot(self) -> f32 {
        if self.is_horizontal() {
            0.0
        } else {
            -90.0 * self.axis_step() as f32
        }
    }

    /// `ItemFrame.setDirection` 的 `yRot`：水平 `90 * get2DDataValue()`，垂直 0。
    pub fn y_rot(self) -> f32 {
        self.two_d().map_or(0.0, |d| 90.0 * f32::from(d))
    }

    /// `Direction.getCounterClockWise()`（仅水平方向）。
    pub const fn counter_clockwise(self) -> Option<Self> {
        match self {
            Self::North => Some(Self::West),
            Self::South => Some(Self::East),
            Self::West => Some(Self::South),
            Self::East => Some(Self::North),
            Self::Down | Self::Up => None,
        }
    }
}

/// 从 779 `UseItemOn` 朝向字节解析最终 `Facing`，支持 `FACING_KEEP` 覆盖。
pub fn resolve_facing(raw: u8, yaw_degrees: f32) -> Result<Facing, PlacementError> {
    if raw == FACING_KEEP {
        Ok(Facing::from_yaw(yaw_degrees))
    } else {
        Facing::from_wire(raw).ok_or(PlacementError::InvalidFacing(raw))
    }
}

/// `HangingEntityItem.useOn` 的贴附格：`clickedPos.relative(face)`；`KEEP` 取点击格自身。
pub fn attachment_pos(
    clicked_pos: (i32, i32, i32),
    raw_facing: u8,
    yaw_degrees: f32,
) -> Result<(i32, i32, i32), PlacementError> {
    let facing = resolve_facing(raw_facing, yaw_degrees)?;
    if raw_facing == FACING_KEEP {
        return Ok(clicked_pos);
    }
    let (dx, dy, dz) = facing.normal();
    Ok((clicked_pos.0 + dx, clicked_pos.1 + dy, clicked_pos.2 + dz))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecorationKind {
    Painting,
    ItemFrame,
    GlowItemFrame,
}

impl DecorationKind {
    /// 由 779 物品 ID 判定（`items.tsv` 中画=1122、展示框=1400、发光=1401）。
    pub fn from_item_id(item_id: u32) -> Option<Self> {
        match item_id {
            1122 => Some(Self::Painting),
            1400 => Some(Self::ItemFrame),
            1401 => Some(Self::GlowItemFrame),
            _ => None,
        }
    }

    /// 由物品注册名判定。
    pub fn from_item_name(name: &str) -> Option<Self> {
        match name {
            "minecraft:painting" | "painting" => Some(Self::Painting),
            "minecraft:item_frame" | "item_frame" => Some(Self::ItemFrame),
            "minecraft:glow_item_frame" | "glow_item_frame" => Some(Self::GlowItemFrame),
            _ => None,
        }
    }

    pub const fn entity_type_name(self) -> &'static str {
        match self {
            Self::Painting => "minecraft:painting",
            Self::ItemFrame => "minecraft:item_frame",
            Self::GlowItemFrame => "minecraft:glow_item_frame",
        }
    }

    pub const fn entity_type_id(self) -> i32 {
        match self {
            Self::Painting => ENTITY_TYPE_ID_PAINTING,
            Self::ItemFrame => ENTITY_TYPE_ID_ITEM_FRAME,
            Self::GlowItemFrame => ENTITY_TYPE_ID_GLOW_ITEM_FRAME,
        }
    }

    pub const fn is_painting(self) -> bool {
        matches!(self, Self::Painting)
    }

    /// 从 26.4.1 `entity_types.tsv` 交叉核对实体类型 ID。
    pub fn registry_entity_type_id(self) -> Option<i32> {
        entity_type_id_from_tsv(self.entity_type_name())
    }
}

/// 从内嵌 26.4.1 `entity_types.tsv` 读取注册表 ID（无外部依赖）。
pub fn entity_type_id_from_tsv(name: &str) -> Option<i32> {
    let normalized = if name.contains(':') {
        name.to_string()
    } else {
        format!("minecraft:{name}")
    };
    for line in include_str!("../../data/779/entity_types.tsv").lines() {
        let Some((id, value)) = line.split_once('\t') else {
            continue;
        };
        if value.trim() == normalized {
            return id.trim().parse().ok();
        }
    }
    None
}

/// 从内嵌 26.4.1 `items.tsv` 读取物品 ID（无外部依赖）。
pub fn item_id_from_tsv(name: &str) -> Option<u32> {
    let normalized = if name.contains(':') {
        name.to_string()
    } else {
        format!("minecraft:{name}")
    };
    for line in include_str!("../../data/779/items.tsv").lines() {
        let mut cols = line.split('\t');
        let Some(id) = cols.next() else { continue };
        if cols.next().map(str::trim) == Some(normalized.as_str()) {
            return id.trim().parse().ok();
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementError {
    InvalidFacing(u8),
    OutOfBuildHeight((i32, i32, i32)),
    UnsupportedSurface((i32, i32, i32)),
    OverlappingHangingEntity,
    NoValidPaintingVariant,
    InvalidItemRotation(u8),
    InvalidEntityId(i32),
    StoreRejected,
}

impl fmt::Display for PlacementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFacing(raw) => write!(f, "invalid facing byte {raw}"),
            Self::OutOfBuildHeight(pos) => write!(f, "position {pos:?} outside build height"),
            Self::UnsupportedSurface(pos) => write!(f, "no supporting surface at {pos:?}"),
            Self::OverlappingHangingEntity => write!(f, "overlaps an existing hanging entity"),
            Self::NoValidPaintingVariant => write!(f, "no painting variant fits the wall"),
            Self::InvalidItemRotation(rot) => write!(f, "rotation {rot} outside 0..7"),
            Self::InvalidEntityId(id) => write!(f, "invalid entity id {id}"),
            Self::StoreRejected => write!(f, "hanging entity store rejected insert"),
        }
    }
}

impl std::error::Error for PlacementError {}

/// 展示框内物品：支持无组件简单栈，也支持直接传入已编码的 26.4.1 `ItemStack.OPTIONAL_STREAM_CODEC` 字节。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FramedItem {
    encoded: Vec<u8>,
}

impl FramedItem {
    pub fn empty() -> Self {
        Self { encoded: vec![0] }
    }

    /// 空组件补丁的普通物品栈：`VarInt(count) + VarInt(itemId) + VarInt(0) + VarInt(0)`。
    pub fn simple(item_id: u32, count: i32) -> Result<Self, PlacementError> {
        if count <= 0 || count > 64 || item_id > i32::MAX as u32 {
            return Err(PlacementError::StoreRejected);
        }
        let mut encoded = Vec::with_capacity(8);
        write_varint(&mut encoded, count);
        write_varint(&mut encoded, item_id as i32);
        write_varint(&mut encoded, 0); // added component patch count
        write_varint(&mut encoded, 0); // removed component patch count
        Ok(Self { encoded })
    }

    /// 复用宿主 `codec::write_item_stack_with_components` 产出的 26.4.1 栈字节。
    pub fn from_encoded(bytes: Vec<u8>) -> Self {
        if bytes.is_empty() {
            Self::empty()
        } else {
            Self { encoded: bytes }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.encoded.first().copied() == Some(0)
    }

    pub fn encoded(&self) -> &[u8] {
        &self.encoded
    }
}

/// 完整挂墙装饰实体状态（放置后由实体表持有，用于重连/区块重入补发与交互）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HangingEntityState {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub kind: DecorationKind,
    pub dimension: String,
    /// `BlockAttachedEntity.pos`（支撑面外侧的贴附格，整数坐标）。
    pub attachment_pos: (i32, i32, i32),
    pub facing: Facing,
    /// 仅画有值；对应 `Painting.DATA_PAINTING_VARIANT_ID`。
    pub painting_variant: Option<PaintingVariant>,
    /// 仅展示框有效；对应 `ItemFrame.DATA_ITEM`。
    pub framed_item: FramedItem,
    /// 仅展示框有效；0..=7，对应 `ItemFrame.DATA_ROTATION`。
    pub item_rotation: u8,
    /// 对应 `Entity` 共享标志位 5（`DATA_SHARED_FLAGS_ID` 的 `0x20`）。
    pub invisible: bool,
}

impl HangingEntityState {
    /// 生成 779 `ClientboundAddEntityPacket` 载荷；`data` 为 `facing.get3DDataValue()`。
    pub fn add_entity_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(48);
        write_varint(&mut out, self.entity_id);
        out.extend_from_slice(&self.uuid);
        write_varint(&mut out, self.kind.entity_type_id());
        for coord in [self.attachment_pos.0, self.attachment_pos.1, self.attachment_pos.2] {
            out.extend_from_slice(&(coord as f64).to_bits().to_be_bytes());
        }
        out.push(0x00); // Vec3.LP_STREAM_CODEC 零速度单字节回退
        out.push(pack_degrees(self.facing.x_rot()));
        out.push(pack_degrees(self.facing.y_rot()));
        out.push(0); // Entity.getYHeadRot() == 0
        write_varint(&mut out, i32::from(self.facing.three_d())); // HangingEntity.data
        out
    }

    /// 生成 779 `ClientboundSetEntityDataPacket` 载荷（朝向 + 画布/展示物品 + 旋转/不可见）。
    pub fn set_entity_data_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32);
        write_varint(&mut out, self.entity_id);

        if self.invisible {
            out.push(ENTITY_DATA_INDEX_FLAGS);
            write_varint(&mut out, ENTITY_DATA_SERIALIZER_BYTE);
            out.push(SHARED_FLAG_INVISIBLE);
        }
        out.push(ENTITY_DATA_INDEX_DIRECTION);
        write_varint(&mut out, ENTITY_DATA_SERIALIZER_DIRECTION);
        out.push(self.facing.three_d());

        if let Some(variant) = self.painting_variant {
            out.push(ENTITY_DATA_INDEX_PAINTING_VARIANT);
            write_varint(&mut out, ENTITY_DATA_SERIALIZER_PAINTING_VARIANT);
            write_painting_variant_direct(&mut out, variant);
        } else {
            out.push(ENTITY_DATA_INDEX_FRAME_ITEM);
            write_varint(&mut out, ENTITY_DATA_SERIALIZER_ITEM_STACK);
            out.extend_from_slice(self.framed_item.encoded());
            out.push(ENTITY_DATA_INDEX_FRAME_ROTATION);
            write_varint(&mut out, ENTITY_DATA_SERIALIZER_INT);
            write_varint(&mut out, i32::from(self.item_rotation));
        }
        out.push(0xff);
        out
    }

    /// 放置/重连恢复时下发的完整帧组：`add_entity` + `set_entity_data`。
    pub fn spawn_frames(&self) -> Vec<(&'static str, Vec<u8>)> {
        vec![
            (PACKET_ADD_ENTITY, self.add_entity_payload()),
            (PACKET_SET_ENTITY_DATA, self.set_entity_data_payload()),
        ]
    }

    /// 移除该实体时下发的 `ClientboundRemoveEntitiesPacket`。
    pub fn remove_frame(&self) -> (&'static str, Vec<u8>) {
        let mut out = Vec::with_capacity(4);
        write_varint(&mut out, 1);
        write_varint(&mut out, self.entity_id);
        (PACKET_REMOVE_ENTITIES, out)
    }

    /// 校验内部状态合法性（用于注入实体表与测试）。
    pub fn validate(&self) -> Result<(), PlacementError> {
        if self.entity_id <= 0 {
            return Err(PlacementError::InvalidEntityId(self.entity_id));
        }
        if self.kind.is_painting() {
            if !self.facing.is_horizontal() {
                return Err(PlacementError::InvalidFacing(self.facing.three_d()));
            }
            if self.painting_variant.is_none() {
                return Err(PlacementError::NoValidPaintingVariant);
            }
        } else if self.item_rotation >= ITEM_FRAME_ROTATIONS {
            return Err(PlacementError::InvalidItemRotation(self.item_rotation));
        }
        if !in_build_height(self.attachment_pos) {
            return Err(PlacementError::OutOfBuildHeight(self.attachment_pos));
        }
        Ok(())
    }

    /// 区块坐标（供追踪半径过滤与区块卸载索引）。
    pub fn chunk_coords(&self) -> (i32, i32) {
        (
            self.attachment_pos.0.div_euclid(16),
            self.attachment_pos.2.div_euclid(16),
        )
    }
}

/// 可注入实体表接口：主会话可把 `PlayWorld` 的实体表适配到此 trait，
/// 也可直接把 [`MemoryHangingEntityStore`] 作为 `PlayWorld` 字段嵌入。
pub trait HangingEntityStore: Send + Sync {
    /// 分配与玩家实体 ID、受管 NPC ID、掉落物/投射物 ID 不冲突的实体 ID。
    fn allocate_entity_id(&self) -> i32;
    /// 判断给定格集合是否与同朝向已有挂墙实体重叠（`HangingEntity.canCoexist`）。
    fn overlaps(&self, dimension: &str, cells: &[(i32, i32, i32)], facing: Facing) -> bool;
    fn insert(&self, state: HangingEntityState) -> Result<(), PlacementError>;
    fn get(&self, entity_id: i32) -> Option<HangingEntityState>;
    fn remove(&self, entity_id: i32) -> Option<HangingEntityState>;
    /// 按维度与区块过滤并回调，供 `entity_spawn_frames_in` / 重连补发使用。
    fn for_each_in_chunk(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
        visit: &mut dyn FnMut(&HangingEntityState),
    );
}

/// `HangingEntityStore` 的默认内存实现；实体 ID 从 `0x2000_0000` 段分配，
/// 与玩家（小整数）、受管实体（`0x4000_0000+`）及四类实体 store 隔离。
#[derive(Default)]
pub struct MemoryHangingEntityStore {
    next_id: Mutex<i32>,
    entries: Mutex<HashMap<i32, HangingEntityState>>,
}

impl MemoryHangingEntityStore {
    pub fn new() -> Self {
        Self {
            next_id: Mutex::new(0x2000_0000),
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn len(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl HangingEntityStore for MemoryHangingEntityStore {
    fn allocate_entity_id(&self) -> i32 {
        let mut counter = self.next_id.lock().unwrap_or_else(|e| e.into_inner());
        let id = *counter;
        *counter = counter.wrapping_add(1).max(0x2000_0000);
        id
    }

    fn overlaps(&self, dimension: &str, cells: &[(i32, i32, i32)], facing: Facing) -> bool {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.values().any(|state| {
            if state.dimension != dimension || state.facing != facing {
                return false;
            }
            let occupied = support_cells(
                state.kind,
                state.attachment_pos,
                state.facing,
                state.painting_variant,
            )
            .unwrap_or_default();
            cells.iter().any(|c| occupied.contains(c))
        })
    }

    fn insert(&self, state: HangingEntityState) -> Result<(), PlacementError> {
        state.validate()?;
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.contains_key(&state.entity_id) {
            return Err(PlacementError::StoreRejected);
        }
        entries.insert(state.entity_id, state);
        Ok(())
    }

    fn get(&self, entity_id: i32) -> Option<HangingEntityState> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&entity_id)
            .cloned()
    }

    fn remove(&self, entity_id: i32) -> Option<HangingEntityState> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&entity_id)
    }

    fn for_each_in_chunk(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
        visit: &mut dyn FnMut(&HangingEntityState),
    ) {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for state in entries.values() {
            if state.dimension == dimension && state.chunk_coords() == (cx, cz) {
                visit(state);
            }
        }
    }
}

/// 放置请求：由 `handle_use_item_on_for` 解析 `ServerboundUseItemOnPacket` 后构造。
#[derive(Debug, Clone)]
pub struct PlaceRequest<'a> {
    pub kind: DecorationKind,
    pub clicked_pos: (i32, i32, i32),
    /// 0..=5 或 [`FACING_KEEP`]。
    pub raw_facing: u8,
    /// 玩家水平朝向（度），仅 `raw_facing == FACING_KEEP` 时用于覆盖朝向。
    pub yaw_degrees: f32,
    /// 预设画布（来自 `painting` 物品 `minecraft:painting_variant` 组件）；`None` 表示按空间自动选取最大面积画布。
    pub painting_variant: Option<PaintingVariant>,
    /// 展示框初始内嵌物品；`None` 表示空框。
    pub framed_item: Option<FramedItem>,
    /// 展示框物品旋转 0..=7；画忽略该字段。
    pub item_rotation: u8,
    pub invisible: bool,
    pub dimension: &'a str,
}

#[derive(Debug, Clone)]
pub struct PlacementOutcome {
    pub state: HangingEntityState,
    /// 26.4.1 `HangingEntity.calculateSupportBox()` 覆盖的支撑格。
    pub support_cells: Vec<(i32, i32, i32)>,
    /// 放置后应下发给actor与追踪范围内观众的帧。
    pub frames: Vec<(&'static str, Vec<u8>)>,
}

/// 26.4.1 `HangingEntity.isSupportingBlock`：`BlockState.isSolid() || DiodeBlock.isDiode()`
/// 的自包含保守近似；宿主可传入基于真实注册表方块状态的谓词替代。
pub fn is_supporting_surface(block_name: &str) -> bool {
    let base = block_name.split('[').next().unwrap_or(block_name);
    let Some(short) = base.strip_prefix("minecraft:") else {
        return false;
    };
    const NON_SOLID: &[&str] = &[
        "air", "cave_air", "void_air", "water", "lava", "bubble_column", "fire", "soul_fire",
        "torch", "soul_torch", "redstone_torch", "wall_torch", "lantern", "soul_lantern",
        "end_rod", "nether_portal", "end_portal", "end_portal_frame", "rail", "powered_rail",
        "detector_rail", "activator_rail", "tripwire", "tripwire_hook", "string", "sculk_vein",
        "bamboo_sapling", "bamboo_shoot", "cactus", "sugar_cane", "vine", "ladder", "kelp",
        "seagrass", "tall_seagrass", "snow", "light", "structure_void", "barrier",
    ];
    if NON_SOLID.contains(&short) || short.ends_with("_flower") || short.ends_with("_torch") {
        return false;
    }
    if short.contains("repeater") || short.contains("comparator") {
        return true;
    }
    const SOLID_FAMILIES: &[&str] = &[
        "stone", "cobblestone", "dirt", "grass_block", "planks", "log", "wood", "wool",
        "concrete", "terracotta", "bricks", "glass", "obsidian", "bedrock", "ore", "sand",
        "gravel", "sandstone", "quartz", "prismarine", "deepslate", "tuff", "calcite",
        "dripstone", "slab", "stairs", "wall", "fence", "fence_gate", "door", "trapdoor",
        "pane", "bars", "chest", "shulker_box", "furnace", "barrel", "hopper", "piston",
        "beacon", "spawner", "nether", "mud", "clay", "snow_block", "ice", "copper",
        "blackstone", "basalt", "end_stone", "purpur", "bone_block", "netherite", "amethyst",
        "moss", "resin", "creaking", "sculk", "hay_block", "melon", "pumpkin", "bookshelf",
        "note_block", "jukebox", "anvil", "enchanting_table", "crafting_table", "cauldron",
        "composter", "target", "honeycomb", "honey_block", "dried_ghast", "tnt",
    ];
    SOLID_FAMILIES.iter().any(|family| short.contains(family))
}

pub fn in_build_height(pos: (i32, i32, i32)) -> bool {
    (MIN_Y..=MAX_Y).contains(&pos.1)
}

/// 26.4.1 `Painting.calculateBoundingBox` → `HangingEntity.calculateSupportBox()` 支撑格集合。
/// 仅水平朝向合法；奇数尺寸以贴附格为中心，偶数尺寸沿 `getCounterClockWise()` / `UP` 偏移半格。
pub fn painting_support_cells(
    attachment_pos: (i32, i32, i32),
    facing: Facing,
    variant: PaintingVariant,
) -> Result<Vec<(i32, i32, i32)>, PlacementError> {
    if !facing.is_horizontal() {
        return Err(PlacementError::InvalidFacing(facing.three_d()));
    }
    let (nx, _, nz) = facing.normal();
    let wall = (
        attachment_pos.0 - nx,
        attachment_pos.1,
        attachment_pos.2 - nz,
    );
    let half_w = (variant.width / 2) as i32;
    let half_h = (variant.height / 2) as i32;

    // 切向为 `direction.getCounterClockWise()` 的单位向量。
    let (t_axis, t_step) = if nx != 0 {
        (2, -nx) // EAST -> NORTH(-Z), WEST -> SOUTH(+Z)
    } else {
        (0, nz) // SOUTH -> EAST(+X), NORTH -> WEST(-X)
    };
    let t_base = if t_axis == 0 {
        attachment_pos.0
    } else {
        attachment_pos.2
    };
    let even_w = variant.width.is_multiple_of(2);
    let t_start = if even_w && t_step == 1 {
        t_base + 1 - half_w
    } else {
        t_base - half_w
    };
    let t_end = if even_w && t_step == 1 {
        t_base + half_w
    } else if even_w {
        t_base + half_w - 1
    } else {
        t_base + half_w
    };
    let y_start = if variant.height.is_multiple_of(2) {
        attachment_pos.1 + 1 - half_h
    } else {
        attachment_pos.1 - half_h
    };
    let y_end = attachment_pos.1 + half_h;

    let mut cells = Vec::with_capacity(variant.area() as usize);
    for y in y_start..=y_end {
        for t in t_start..=t_end {
            let cell = if t_axis == 0 {
                (t, y, wall.2)
            } else {
                (wall.0, y, t)
            };
            cells.push(cell);
        }
    }
    Ok(cells)
}

/// `ItemFrame#createBoundingBox` → `calculateSupportBox()` 的单格支撑坐标（6 方向均合法）。
pub fn frame_support_cell(
    attachment_pos: (i32, i32, i32),
    facing: Facing,
) -> (i32, i32, i32) {
    let (dx, dy, dz) = facing.normal();
    (
        attachment_pos.0 - dx,
        attachment_pos.1 - dy,
        attachment_pos.2 - dz,
    )
}

/// 通用支撑格计算。
pub fn support_cells(
    kind: DecorationKind,
    attachment_pos: (i32, i32, i32),
    facing: Facing,
    variant: Option<PaintingVariant>,
) -> Result<Vec<(i32, i32, i32)>, PlacementError> {
    if kind.is_painting() {
        painting_support_cells(attachment_pos, facing, variant.unwrap_or(PAINTING_VARIANTS[0]))
    } else {
        Ok(vec![frame_support_cell(attachment_pos, facing)])
    }
}

/// 阶段 1：纯校验与帧构造，不写入实体表（供主机预演与单元测试）。
pub fn validate_placement(
    request: &PlaceRequest<'_>,
    is_solid: impl Fn(&(i32, i32, i32)) -> bool,
    store: &dyn HangingEntityStore,
    entity_id: i32,
    uuid: [u8; 16],
) -> Result<PlacementOutcome, PlacementError> {
    if entity_id <= 0 {
        return Err(PlacementError::InvalidEntityId(entity_id));
    }
    if !request.kind.is_painting() && request.item_rotation >= ITEM_FRAME_ROTATIONS {
        return Err(PlacementError::InvalidItemRotation(request.item_rotation));
    }
    let facing = resolve_facing(request.raw_facing, request.yaw_degrees)?;
    if request.kind.is_painting() && !facing.is_horizontal() {
        return Err(PlacementError::InvalidFacing(request.raw_facing));
    }
    let pos = if request.raw_facing == FACING_KEEP {
        request.clicked_pos
    } else {
        let (dx, dy, dz) = facing.normal();
        (
            request.clicked_pos.0 + dx,
            request.clicked_pos.1 + dy,
            request.clicked_pos.2 + dz,
        )
    };
    if !in_build_height(pos) {
        return Err(PlacementError::OutOfBuildHeight(pos));
    }

    let chosen_variant = if request.kind.is_painting() {
        // `Painting.create`：先按最大面积挑选，再在最大面积集合中随机；这里确定性选取面积最大的首个。
        let candidates: Vec<PaintingVariant> = match request.painting_variant {
            Some(variant) => vec![variant],
            None => {
                let mut all: Vec<PaintingVariant> = PAINTING_VARIANTS
                    .iter()
                    .copied()
                    .filter(|v| v.placeable)
                    .collect();
                all.sort_by(|a, b| b.area().cmp(&a.area()).then_with(|| a.name.cmp(b.name)));
                all
            }
        };
        let mut selected = None;
        let mut overlapped = false;
        for variant in candidates {
            let cells = painting_support_cells(pos, facing, variant)?;
            if cells.iter().any(|c| !in_build_height(*c) || !is_solid(c)) {
                continue;
            }
            if store.overlaps(request.dimension, &cells, facing) {
                overlapped = true;
                continue;
            }
            selected = Some((variant, cells));
            break;
        }
        Some(selected.ok_or(if overlapped {
            PlacementError::OverlappingHangingEntity
        } else {
            PlacementError::NoValidPaintingVariant
        })?)
    } else {
        let cells = vec![frame_support_cell(pos, facing)];
        if !in_build_height(cells[0]) || !is_solid(&cells[0]) {
            return Err(PlacementError::UnsupportedSurface(cells[0]));
        }
        if store.overlaps(request.dimension, &cells, facing) {
            return Err(PlacementError::OverlappingHangingEntity);
        }
        None
    };

    let (variant, support_cells) = match chosen_variant {
        Some((variant, cells)) => (Some(variant), cells),
        None => (None, vec![frame_support_cell(pos, facing)]),
    };
    let state = HangingEntityState {
        entity_id,
        uuid,
        kind: request.kind,
        dimension: request.dimension.to_string(),
        attachment_pos: pos,
        facing,
        painting_variant: variant,
        framed_item: if request.kind.is_painting() {
            FramedItem::empty()
        } else {
            request.framed_item.clone().unwrap_or_else(FramedItem::empty)
        },
        item_rotation: if request.kind.is_painting() {
            0
        } else {
            request.item_rotation
        },
        invisible: request.invisible,
    };
    state.validate()?;
    let frames = state.spawn_frames();
    Ok(PlacementOutcome {
        state,
        support_cells,
        frames,
    })
}

/// 阶段 2：分配实体 ID、构造稳定 UUID、校验并写入注入的实体表。
pub fn place_hanging(
    request: &PlaceRequest<'_>,
    is_solid: impl Fn(&(i32, i32, i32)) -> bool,
    store: &dyn HangingEntityStore,
) -> Result<PlacementOutcome, PlacementError> {
    let entity_id = store.allocate_entity_id();
    let uuid = stable_uuid(
        request.dimension,
        request.kind,
        request.clicked_pos,
        request.raw_facing,
        entity_id,
    );
    let outcome = validate_placement(request, is_solid, store, entity_id, uuid)?;
    store.insert(outcome.state.clone())?;
    Ok(outcome)
}

/// 展示框内物品旋转（0..=7 循环，对齐 `ItemFrame#setRotation` 的 `% 8`）。
pub fn rotate_framed_item(state: &mut HangingEntityState, delta: i32) -> u8 {
    if state.kind.is_painting() {
        return state.item_rotation;
    }
    state.item_rotation = (i32::from(state.item_rotation) + delta)
        .rem_euclid(i32::from(ITEM_FRAME_ROTATIONS)) as u8;
    state.item_rotation
}

/// 写入 26.4.1 VarInt（有符号 32 位，LEB128）。
pub fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
}

/// 读取 26.4.1 VarInt；返回 `(value, 已消费字节数)`。
pub fn read_varint(bytes: &[u8], pos: &mut usize) -> Option<i32> {
    let mut result: u32 = 0;
    for shift in (0..35).step_by(7) {
        let &byte = bytes.get(*pos)?;
        *pos += 1;
        result |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(result as i32);
        }
    }
    None
}

/// 写入 UTF-8 `String`（VarInt 长度前缀 + 字节）。
pub fn write_string(out: &mut Vec<u8>, value: &str) {
    write_varint(out, value.len() as i32);
    out.extend_from_slice(value.as_bytes());
}

/// `Mth.packDegrees`：`(int)(deg * 256 / 360)` 取低 8 位。
pub fn pack_degrees(degrees: f32) -> u8 {
    (degrees * 256.0 / 360.0) as i32 as u8
}

/// `Mth.unpackDegrees`：`byte * 360 / 256`。
pub fn unpack_degrees(encoded: u8) -> f32 {
    f32::from(encoded as i8) * 360.0 / 256.0
}

/// `PaintingVariant.STREAM_CODEC` 的直接 holder 形式：
/// `VarInt(0)` + `VarInt(width)` + `VarInt(height)` + `String(asset_id)` +
/// `Optional<Component>(title=absent)` + `Optional<Component>(author=absent)`。
pub fn write_painting_variant_direct(out: &mut Vec<u8>, variant: PaintingVariant) {
    write_varint(out, PAINTING_VARIANT_DIRECT_HOLDER_ID);
    write_varint(out, i32::from(variant.width));
    write_varint(out, i32::from(variant.height));
    write_string(out, &format!("minecraft:{}", variant.name));
    out.push(0x00); // title Optional.empty
    out.push(0x00); // author Optional.empty
}

/// 由上下文派生的稳定 UUID（无随机数、无外部依赖，版本 4 位型 + RFC4122 variant）。
fn stable_uuid(
    dimension: &str,
    kind: DecorationKind,
    clicked_pos: (i32, i32, i32),
    raw_facing: u8,
    entity_id: i32,
) -> [u8; 16] {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut mix = |byte: u8| {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    };
    for byte in dimension.as_bytes() {
        mix(*byte);
    }
    mix(kind.entity_type_id() as u8);
    for coord in [clicked_pos.0, clicked_pos.1, clicked_pos.2, entity_id] {
        for byte in coord.to_le_bytes() {
            mix(byte);
        }
    }
    mix(raw_facing);
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&hash.to_be_bytes());
    let mut second = hash ^ 0x9e37_79b9_7f4a_7c15;
    second = second.wrapping_mul(0x0100_0000_01b3);
    out[8..].copy_from_slice(&second.to_be_bytes());
    out[6] = (out[6] & 0x0f) | 0x40;
    out[8] = (out[8] & 0x3f) | 0x80;
    out
}

/// 解析 779 `ClientboundAddEntityPacket` 字段，用于帧断言与回归测试。
#[derive(Debug, Clone, PartialEq)]
pub struct AddEntityFields {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub type_id: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub movement_tag: u8,
    pub x_rot: u8,
    pub y_rot: u8,
    pub y_head_rot: u8,
    pub data: i32,
}

pub fn parse_add_entity_payload(bytes: &[u8]) -> Option<AddEntityFields> {
    let mut pos = 0;
    let entity_id = read_varint(bytes, &mut pos)?;
    let uuid: [u8; 16] = bytes.get(pos..pos + 16)?.try_into().ok()?;
    pos += 16;
    let type_id = read_varint(bytes, &mut pos)?;
    let mut coords = [0.0_f64; 3];
    for coord in &mut coords {
        let raw: [u8; 8] = bytes.get(pos..pos + 8)?.try_into().ok()?;
        *coord = f64::from_be_bytes(raw);
        pos += 8;
    }
    let movement_tag = *bytes.get(pos)?;
    pos += 1;
    let x_rot = *bytes.get(pos)?;
    let y_rot = *bytes.get(pos + 1)?;
    let y_head_rot = *bytes.get(pos + 2)?;
    pos += 3;
    let data = read_varint(bytes, &mut pos)?;
    if pos != bytes.len() {
        return None;
    }
    Some(AddEntityFields {
        entity_id,
        uuid,
        type_id,
        x: coords[0],
        y: coords[1],
        z: coords[2],
        movement_tag,
        x_rot,
        y_rot,
        y_head_rot,
        data,
    })
}

/// 解析 779 `ClientboundSetEntityDataPacket` 的槽位条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetEntityDataField {
    pub index: u8,
    pub serializer: i32,
    pub value: Vec<u8>,
}

pub fn parse_set_entity_data_payload(bytes: &[u8]) -> Option<(i32, Vec<SetEntityDataField>)> {
    let mut pos = 0;
    let entity_id = read_varint(bytes, &mut pos)?;
    let mut fields = Vec::new();
    loop {
        let index = *bytes.get(pos)?;
        pos += 1;
        if index == 0xff {
            break;
        }
        let serializer = read_varint(bytes, &mut pos)?;
        let start = pos;
        match serializer {
            ENTITY_DATA_SERIALIZER_BYTE | ENTITY_DATA_SERIALIZER_DIRECTION => {
                pos += 1;
            }
            ENTITY_DATA_SERIALIZER_INT => {
                read_varint(bytes, &mut pos)?;
            }
            ENTITY_DATA_SERIALIZER_ITEM_STACK => {
                let count = read_varint(bytes, &mut pos)?;
                if count > 0 {
                    read_varint(bytes, &mut pos)?; // item id
                    let added = read_varint(bytes, &mut pos)?;
                    let removed = read_varint(bytes, &mut pos)?;
                    for _ in 0..(added + removed) {
                        read_varint(bytes, &mut pos)?; // component type id
                        if added > 0 {
                            // 组件值长度由具体组件决定；测试仅覆盖空补丁。
                            return None;
                        }
                    }
                }
            }
            ENTITY_DATA_SERIALIZER_PAINTING_VARIANT => {
                let holder_id = read_varint(bytes, &mut pos)?;
                if holder_id == 0 {
                    read_varint(bytes, &mut pos)?; // width
                    read_varint(bytes, &mut pos)?; // height
                    let len = read_varint(bytes, &mut pos)?;
                    pos = pos.checked_add(len.max(0) as usize)?;
                    pos += 2; // title + author optional absent
                }
            }
            _ => return None,
        }
        fields.push(SetEntityDataField {
            index,
            serializer,
            value: bytes[start..pos].to_vec(),
        });
    }
    if pos != bytes.len() {
        return None;
    }
    Some((entity_id, fields))
}
