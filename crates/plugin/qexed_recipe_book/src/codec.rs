//! 26.4.1（协议 779）配方之书四类帧的纯函数编解码。
//!
//! 线格式依据 `joined-26.4.1.jar` 的 `javap -c -p` 逐字段核实：
//! - `ClientboundUpdateRecipesPacket`：`ByteBufCodecs.map(ResourceKey.streamCodec, RecipePropertySet.STREAM_CODEC)` +
//!   `SelectableRecipe$SingleInputSet.noRecipeCodec()`；
//! - `ClientboundRecipeBookAddPacket`：`List<Entry>` + `bool replace`，
//!   其中 `Entry = RecipeDisplayEntry + byte flags`；
//! - `ClientboundRecipeBookSettingsPacket`：4 × `TypeSettings(open, filtering)`；
//! - `ServerboundPlaceRecipePacket`：`CONTAINER_ID(VarInt) + RecipeDisplayId(VarInt) + BOOL`。
//!
//! 注册表 ID 顺序与 `crates/status/qexed_play_world/src/crafting.rs` 及
//! `official/26.4.1.json` 一致；本模块仅做线格式校验，不依赖运行时 Registry，
//! 物品/分类越界由上层配方之书状态机结合 779 注册表复核。

use std::fmt;

/// 779 Play Clientbound `minecraft:update_recipes`（137）。
pub const PACKET_UPDATE_RECIPES: &str = "minecraft:update_recipes";
/// 779 Play Clientbound `minecraft:recipe_book_add`（76）。
pub const PACKET_RECIPE_BOOK_ADD: &str = "minecraft:recipe_book_add";
/// 779 Play Clientbound `minecraft:recipe_book_remove`（77）。
pub const PACKET_RECIPE_BOOK_REMOVE: &str = "minecraft:recipe_book_remove";
/// 779 Play Clientbound `minecraft:recipe_book_settings`（78）。
pub const PACKET_RECIPE_BOOK_SETTINGS: &str = "minecraft:recipe_book_settings";
/// 779 Play Serverbound `minecraft:place_recipe`（39）。
pub const SERVERBOUND_PLACE_RECIPE: &str = "minecraft:place_recipe";

/// `Registries.RECIPE_DISPLAY` 顺序：`crafting_shapeless`。
pub const RECIPE_DISPLAY_SHAPELESS: i32 = 0;
/// `Registries.RECIPE_DISPLAY` 顺序：`crafting_shaped`。
pub const RECIPE_DISPLAY_SHAPED: i32 = 1;
/// `Registries.RECIPE_DISPLAY` 顺序：`furnace`。
pub const RECIPE_DISPLAY_FURNACE: i32 = 2;
/// `Registries.RECIPE_DISPLAY` 顺序：`stonecutter`。
pub const RECIPE_DISPLAY_STONECUTTER: i32 = 3;
/// `Registries.RECIPE_DISPLAY` 顺序：`smithing`（保留常量；本 crate 不生成该显示）。
pub const RECIPE_DISPLAY_SMITHING: i32 = 4;

/// `Registries.RECIPE_BOOK_CATEGORY`：工作台建筑方块。
pub const CATEGORY_CRAFTING_BUILDING_BLOCKS: i32 = 0;
/// `Registries.RECIPE_BOOK_CATEGORY`：工作台红石。
pub const CATEGORY_CRAFTING_REDSTONE: i32 = 1;
/// `Registries.RECIPE_BOOK_CATEGORY`：工作台装备。
pub const CATEGORY_CRAFTING_EQUIPMENT: i32 = 2;
/// `Registries.RECIPE_BOOK_CATEGORY`：工作台杂项。
pub const CATEGORY_CRAFTING_MISC: i32 = 3;
/// `Registries.RECIPE_BOOK_CATEGORY`：熔炉食物。
pub const CATEGORY_FURNACE_FOOD: i32 = 4;
/// `Registries.RECIPE_BOOK_CATEGORY`：熔炉方块。
pub const CATEGORY_FURNACE_BLOCKS: i32 = 5;
/// `Registries.RECIPE_BOOK_CATEGORY`：熔炉杂项。
pub const CATEGORY_FURNACE_MISC: i32 = 6;
/// `Registries.RECIPE_BOOK_CATEGORY`：高炉方块。
pub const CATEGORY_BLAST_FURNACE_BLOCKS: i32 = 7;
/// `Registries.RECIPE_BOOK_CATEGORY`：高炉杂项。
pub const CATEGORY_BLAST_FURNACE_MISC: i32 = 8;
/// `Registries.RECIPE_BOOK_CATEGORY`：烟熏炉食物。
pub const CATEGORY_SMOKER_FOOD: i32 = 9;
/// `Registries.RECIPE_BOOK_CATEGORY`：切石机。
pub const CATEGORY_STONECUTTER: i32 = 10;
/// `Registries.RECIPE_BOOK_CATEGORY`：锻造台。
pub const CATEGORY_SMITHING: i32 = 11;
/// `Registries.RECIPE_BOOK_CATEGORY`：营火。
pub const CATEGORY_CAMPFIRE: i32 = 12;
/// `RecipeBookCategories` 注册数量。
pub const CATEGORY_COUNT: i32 = 13;

/// `Registries.SLOT_DISPLAY`：`empty`。
pub const SLOT_DISPLAY_EMPTY: i32 = 0;
/// `Registries.SLOT_DISPLAY`：`any_fuel`。
pub const SLOT_DISPLAY_ANY_FUEL: i32 = 1;
/// `Registries.SLOT_DISPLAY`：`item`。
pub const SLOT_DISPLAY_ITEM: i32 = 4;
/// `Registries.SLOT_DISPLAY`：`item_stack`。
pub const SLOT_DISPLAY_ITEM_STACK: i32 = 5;
/// `Registries.SLOT_DISPLAY`：`tag`。
pub const SLOT_DISPLAY_TAG: i32 = 6;

/// `ClientboundRecipeBookAddPacket.Entry.FLAG_NOTIFICATION`。
pub const FLAG_NOTIFICATION: u8 = 0x01;
/// `ClientboundRecipeBookAddPacket.Entry.FLAG_HIGHLIGHT`。
pub const FLAG_HIGHLIGHT: u8 = 0x02;

const MAX_VARINT_BYTES: usize = 5;
const MAX_STRING_LEN: i32 = 32_767;
const MAX_COLLECTION_LEN: i32 = 16_384;
const MAX_ENTRIES: i32 = 16_384;

/// 帧解码错误：任何非法输入都必须失败，不静默丢弃字节。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    /// 剩余字节不足以读出一个字段。
    Truncated,
    /// 解析完整个包后仍有尾随字节。
    TrailingBytes(usize),
    /// VarInt 超过 5 字节或第 5 字节越界。
    InvalidVarInt,
    /// 注册表 ID、分类、布尔值或其它枚举越界。
    OutOfRange(&'static str, i64),
    /// UTF-8 或 ResourceLocation 标识符非法。
    InvalidIdentifier(String),
    /// 集合长度越界/为负。
    InvalidLength(i32),
    /// 非空的 `DataComponentPatch`（本 crate 仅生成空补丁）。
    Unsupported(&'static str),
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("truncated 26.4.1 recipe book frame"),
            Self::TrailingBytes(n) => write!(f, "{n} trailing bytes in recipe book frame"),
            Self::InvalidVarInt => f.write_str("invalid VarInt in recipe book frame"),
            Self::OutOfRange(field, value) => {
                write!(f, "out-of-range {field} = {value} in recipe book frame")
            }
            Self::InvalidIdentifier(value) => write!(f, "invalid identifier `{value}`"),
            Self::InvalidLength(len) => write!(f, "invalid collection length {len}"),
            Self::Unsupported(what) => write!(f, "unsupported recipe book payload: {what}"),
        }
    }
}

impl std::error::Error for CodecError {}

/// `HolderSet<T>` 的线表示（`ByteBufCodecs.holderSet`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HolderSet {
    /// 0 + Identifier（物品标签，如 `#minecraft:planks` 去掉 `#` 后传输）。
    Tag(String),
    /// `(size + 1)` + size 个 VarInt 物品注册表 ID（直接注册条目）。
    Direct(Vec<u32>),
}

/// `SlotDisplay.STREAM_CODEC` 中本插件生成/接受的子集。
#[derive(Debug, Clone, PartialEq)]
pub enum SlotDisplay {
    Empty,
    AnyFuel,
    Item(u32),
    ItemStack { item: u32, count: i32 },
    Tag(HolderSet),
}

/// `RecipeDisplay.STREAM_CODEC` 的四种显示类型。
#[derive(Debug, Clone, PartialEq)]
pub enum RecipeDisplay {
    Shapeless {
        ingredients: Vec<SlotDisplay>,
        result: SlotDisplay,
        station: SlotDisplay,
    },
    Shaped {
        width: i32,
        height: i32,
        ingredients: Vec<SlotDisplay>,
        result: SlotDisplay,
        station: SlotDisplay,
    },
    Furnace {
        ingredient: SlotDisplay,
        fuel: SlotDisplay,
        result: SlotDisplay,
        station: SlotDisplay,
        duration: i32,
        experience: f32,
    },
    Stonecutter {
        input: SlotDisplay,
        result: SlotDisplay,
        station: SlotDisplay,
    },
}

/// `RecipeDisplayEntry.STREAM_CODEC`。
#[derive(Debug, Clone, PartialEq)]
pub struct RecipeDisplayEntry {
    /// `RecipeDisplayId.index`。
    pub id: i32,
    pub display: RecipeDisplay,
    /// `OptionalInt group`（`0` 空，否则 `value + 1`）。
    pub group: Option<i32>,
    /// `RecipeBookCategory` 注册表 ID（`0..=12`）。
    pub category: i32,
    /// `Optional<List<Ingredient>> craftingRequirements`。
    pub crafting_requirements: Option<Vec<HolderSet>>,
}

/// `ClientboundRecipeBookAddPacket.Entry`。
#[derive(Debug, Clone, PartialEq)]
pub struct RecipeBookAddEntry {
    pub contents: RecipeDisplayEntry,
    pub flags: u8,
}

/// `ClientboundRecipeBookAddPacket`。
#[derive(Debug, Clone, PartialEq)]
pub struct RecipeBookAdd {
    pub entries: Vec<RecipeBookAddEntry>,
    pub replace: bool,
}

/// `ClientboundUpdateRecipesPacket` 的 `itemSets` 映射条目：
/// `(ResourceKey<RecipePropertySet> Identifier, RecipePropertySet 物品 ID 列表)`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemSetEntry {
    pub key: String,
    pub items: Vec<u32>,
}

/// `SelectableRecipe$SingleInputEntry.noRecipeCodec()`：
/// 输入 `Ingredient` + 选项 `SlotDisplay`。
#[derive(Debug, Clone, PartialEq)]
pub struct StonecutterSelectableEntry {
    pub input: HolderSet,
    pub option_display: SlotDisplay,
}

/// `ClientboundUpdateRecipesPacket`。
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateRecipes {
    pub item_sets: Vec<ItemSetEntry>,
    pub stonecutter_recipes: Vec<StonecutterSelectableEntry>,
}

/// `RecipeBookSettings$TypeSettings`。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TypeSettings {
    pub open: bool,
    pub filtering: bool,
}

/// `ClientboundRecipeBookSettingsPacket`：4 组开关与书打开标志。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecipeBookSettings {
    pub crafting: TypeSettings,
    pub furnace: TypeSettings,
    pub blast_furnace: TypeSettings,
    pub smoker: TypeSettings,
}

/// `ServerboundPlaceRecipePacket` 的线字段。
///
/// 26.4.1 线格式不包含书类别：客户端发送 `RecipeDisplayId.index`，
/// 书类别由服务端在 [`crate::book::RecipeBook`] 中按该显示条目查得。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceRecipePacket {
    /// 合成容器窗口 ID（如 0 背包、21 工作台）。
    pub container_id: i32,
    /// `RecipeDisplayId.index`。
    pub recipe_index: i32,
    /// 是否 shift 放置最大数量。
    pub use_max_items: bool,
}

/// 严格字节读取器。
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], CodecError> {
        let end = self.pos.checked_add(len).ok_or(CodecError::Truncated)?;
        let slice = self.bytes.get(self.pos..end).ok_or(CodecError::Truncated)?;
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, CodecError> {
        Ok(self.take(1)?[0])
    }

    fn varint(&mut self) -> Result<i32, CodecError> {
        let mut value: u32 = 0;
        for i in 0..MAX_VARINT_BYTES {
            let byte = self.u8()?;
            if i == MAX_VARINT_BYTES - 1 && (byte & 0xF0) != 0 {
                return Err(CodecError::InvalidVarInt);
            }
            value |= u32::from(byte & 0x7F) << (7 * i);
            if (byte & 0x80) == 0 {
                return Ok(value as i32);
            }
        }
        Err(CodecError::InvalidVarInt)
    }

    fn bool(&mut self) -> Result<bool, CodecError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(CodecError::OutOfRange("bool", i64::from(other))),
        }
    }

    fn f32_be(&mut self) -> Result<f32, CodecError> {
        let bytes: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| CodecError::Truncated)?;
        Ok(f32::from_be_bytes(bytes))
    }

    fn string(&mut self) -> Result<String, CodecError> {
        let len = self.varint()?;
        if !(0..=MAX_STRING_LEN).contains(&len) {
            return Err(CodecError::InvalidLength(len));
        }
        let bytes = self.take(len as usize)?;
        String::from_utf8(bytes.to_vec())
            .map_err(|_| CodecError::InvalidIdentifier("invalid UTF-8".to_string()))
    }

    fn identifier(&mut self) -> Result<String, CodecError> {
        let value = self.string()?;
        if valid_identifier(&value) {
            Ok(value)
        } else {
            Err(CodecError::InvalidIdentifier(value))
        }
    }

    fn count(&mut self, max: i32) -> Result<usize, CodecError> {
        let len = self.varint()?;
        if len < 0 || len > max {
            return Err(CodecError::InvalidLength(len));
        }
        Ok(len as usize)
    }

    fn finish(self) -> Result<(), CodecError> {
        if self.pos == self.bytes.len() {
            Ok(())
        } else {
            Err(CodecError::TrailingBytes(self.bytes.len() - self.pos))
        }
    }
}

/// 校验 ResourceLocation 标识符（`namespace:path`，省略命名空间时默认 `minecraft`）。
#[must_use]
pub fn valid_identifier(value: &str) -> bool {
    let (namespace, path) = match value.split_once(':') {
        Some((ns, path)) => (ns, path),
        None => ("minecraft", value),
    };
    let valid_ns = !namespace.is_empty()
        && namespace.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-')
        });
    let valid_path = !path.is_empty()
        && path.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.' | b'-' | b'/')
        });
    valid_ns && valid_path
}

fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut remaining = value as u32;
    loop {
        let mut byte = (remaining & 0x7F) as u8;
        remaining >>= 7;
        if remaining != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if remaining == 0 {
            break;
        }
    }
}

fn write_bool(out: &mut Vec<u8>, value: bool) {
    out.push(u8::from(value));
}

fn write_string(out: &mut Vec<u8>, value: &str) {
    let len = value.len().min(MAX_STRING_LEN as usize) as i32;
    write_varint(out, len);
    out.extend_from_slice(value.as_bytes());
}

fn write_holder_set(out: &mut Vec<u8>, set: &HolderSet) {
    match set {
        HolderSet::Tag(tag) => {
            write_varint(out, 0);
            write_string(out, tag);
        }
        HolderSet::Direct(ids) => {
            write_varint(out, ids.len() as i32 + 1);
            for id in ids {
                write_varint(out, *id as i32);
            }
        }
    }
}

fn read_holder_set(reader: &mut Reader<'_>) -> Result<HolderSet, CodecError> {
    let tag_or_size = reader.varint()?;
    if tag_or_size == 0 {
        return Ok(HolderSet::Tag(reader.identifier()?));
    }
    // `ByteBufCodecs.holderSet`：直接列表以 `size + 1` 开头，随后恰好 size 个 holder VarInt。
    if !(1..=MAX_COLLECTION_LEN + 1).contains(&tag_or_size) {
        return Err(CodecError::InvalidLength(tag_or_size));
    }
    let count = (tag_or_size - 1) as usize;
    let mut ids = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let id = reader.varint()?;
        if id < 0 || (id as u32) > 65_535 {
            return Err(CodecError::OutOfRange("item_registry_id", i64::from(id)));
        }
        ids.push(id as u32);
    }
    Ok(HolderSet::Direct(ids))
}

fn write_slot_display(out: &mut Vec<u8>, slot: &SlotDisplay) {
    match slot {
        SlotDisplay::Empty => write_varint(out, SLOT_DISPLAY_EMPTY),
        SlotDisplay::AnyFuel => write_varint(out, SLOT_DISPLAY_ANY_FUEL),
        SlotDisplay::Item(id) => {
            write_varint(out, SLOT_DISPLAY_ITEM);
            write_varint(out, *id as i32);
        }
        SlotDisplay::ItemStack { item, count } => {
            write_varint(out, SLOT_DISPLAY_ITEM_STACK);
            write_varint(out, *item as i32);
            write_varint(out, *count);
            write_varint(out, 0); // added data components
            write_varint(out, 0); // removed data components
        }
        SlotDisplay::Tag(set) => {
            write_varint(out, SLOT_DISPLAY_TAG);
            write_holder_set(out, set);
        }
    }
}

fn read_slot_display(reader: &mut Reader<'_>) -> Result<SlotDisplay, CodecError> {
    let kind = reader.varint()?;
    match kind {
        SLOT_DISPLAY_EMPTY => Ok(SlotDisplay::Empty),
        SLOT_DISPLAY_ANY_FUEL => Ok(SlotDisplay::AnyFuel),
        SLOT_DISPLAY_ITEM => {
            let id = reader.varint()?;
            if id < 0 || (id as u32) > 65_535 {
                return Err(CodecError::OutOfRange("slot_display_item", i64::from(id)));
            }
            Ok(SlotDisplay::Item(id as u32))
        }
        SLOT_DISPLAY_ITEM_STACK => {
            let item = reader.varint()?;
            let count = reader.varint()?;
            if item < 0 || (item as u32) > 65_535 {
                return Err(CodecError::OutOfRange("slot_display_item", i64::from(item)));
            }
            if count <= 0 || count > 99 {
                return Err(CodecError::OutOfRange(
                    "slot_display_count",
                    i64::from(count),
                ));
            }
            let added = reader.varint()?;
            let removed = reader.varint()?;
            if added != 0 || removed != 0 {
                return Err(CodecError::Unsupported("non-empty DataComponentPatch"));
            }
            Ok(SlotDisplay::ItemStack {
                item: item as u32,
                count,
            })
        }
        SLOT_DISPLAY_TAG => Ok(SlotDisplay::Tag(read_holder_set(reader)?)),
        other => Err(CodecError::OutOfRange("slot_display_id", i64::from(other))),
    }
}

fn write_recipe_display(out: &mut Vec<u8>, display: &RecipeDisplay) {
    match display {
        RecipeDisplay::Shapeless {
            ingredients,
            result,
            station,
        } => {
            write_varint(out, RECIPE_DISPLAY_SHAPELESS);
            write_varint(out, ingredients.len() as i32);
            for slot in ingredients {
                write_slot_display(out, slot);
            }
            write_slot_display(out, result);
            write_slot_display(out, station);
        }
        RecipeDisplay::Shaped {
            width,
            height,
            ingredients,
            result,
            station,
        } => {
            write_varint(out, RECIPE_DISPLAY_SHAPED);
            write_varint(out, *width);
            write_varint(out, *height);
            write_varint(out, ingredients.len() as i32);
            for slot in ingredients {
                write_slot_display(out, slot);
            }
            write_slot_display(out, result);
            write_slot_display(out, station);
        }
        RecipeDisplay::Furnace {
            ingredient,
            fuel,
            result,
            station,
            duration,
            experience,
        } => {
            write_varint(out, RECIPE_DISPLAY_FURNACE);
            write_slot_display(out, ingredient);
            write_slot_display(out, fuel);
            write_slot_display(out, result);
            write_slot_display(out, station);
            write_varint(out, *duration);
            out.extend_from_slice(&experience.to_be_bytes());
        }
        RecipeDisplay::Stonecutter {
            input,
            result,
            station,
        } => {
            write_varint(out, RECIPE_DISPLAY_STONECUTTER);
            write_slot_display(out, input);
            write_slot_display(out, result);
            write_slot_display(out, station);
        }
    }
}

fn read_recipe_display(reader: &mut Reader<'_>) -> Result<RecipeDisplay, CodecError> {
    let kind = reader.varint()?;
    match kind {
        RECIPE_DISPLAY_SHAPELESS => {
            let count = reader.count(9)?;
            let mut ingredients = Vec::with_capacity(count);
            for _ in 0..count {
                ingredients.push(read_slot_display(reader)?);
            }
            let result = read_slot_display(reader)?;
            let station = read_slot_display(reader)?;
            Ok(RecipeDisplay::Shapeless {
                ingredients,
                result,
                station,
            })
        }
        RECIPE_DISPLAY_SHAPED => {
            let width = reader.varint()?;
            let height = reader.varint()?;
            if !(1..=3).contains(&width) || !(1..=3).contains(&height) {
                return Err(CodecError::OutOfRange(
                    "shaped_dimensions",
                    i64::from(width),
                ));
            }
            let count = reader.count(9)?;
            if count != (width * height) as usize {
                return Err(CodecError::OutOfRange(
                    "shaped_ingredients_len",
                    count as i64,
                ));
            }
            let mut ingredients = Vec::with_capacity(count);
            for _ in 0..count {
                ingredients.push(read_slot_display(reader)?);
            }
            let result = read_slot_display(reader)?;
            let station = read_slot_display(reader)?;
            Ok(RecipeDisplay::Shaped {
                width,
                height,
                ingredients,
                result,
                station,
            })
        }
        RECIPE_DISPLAY_FURNACE => {
            let ingredient = read_slot_display(reader)?;
            let fuel = read_slot_display(reader)?;
            if fuel != SlotDisplay::AnyFuel {
                return Err(CodecError::OutOfRange("furnace_fuel_display", 0));
            }
            let result = read_slot_display(reader)?;
            let station = read_slot_display(reader)?;
            let duration = reader.varint()?;
            if duration <= 0 || duration > 20_000 {
                return Err(CodecError::OutOfRange(
                    "furnace_duration",
                    i64::from(duration),
                ));
            }
            let experience = reader.f32_be()?;
            Ok(RecipeDisplay::Furnace {
                ingredient,
                fuel,
                result,
                station,
                duration,
                experience,
            })
        }
        RECIPE_DISPLAY_STONECUTTER => {
            let input = read_slot_display(reader)?;
            let result = read_slot_display(reader)?;
            let station = read_slot_display(reader)?;
            Ok(RecipeDisplay::Stonecutter {
                input,
                result,
                station,
            })
        }
        other => Err(CodecError::OutOfRange(
            "recipe_display_id",
            i64::from(other),
        )),
    }
}

fn write_optional_varint(out: &mut Vec<u8>, value: Option<i32>) {
    match value {
        None => write_varint(out, 0),
        Some(v) => write_varint(out, v + 1),
    }
}

fn read_optional_varint(reader: &mut Reader<'_>) -> Result<Option<i32>, CodecError> {
    let encoded = reader.varint()?;
    if encoded < 0 {
        return Err(CodecError::OutOfRange(
            "optional_var_int",
            i64::from(encoded),
        ));
    }
    Ok(if encoded == 0 {
        None
    } else {
        Some(encoded - 1)
    })
}

fn write_display_entry(out: &mut Vec<u8>, entry: &RecipeDisplayEntry) {
    write_varint(out, entry.id);
    write_recipe_display(out, &entry.display);
    write_optional_varint(out, entry.group);
    write_varint(out, entry.category);
    match &entry.crafting_requirements {
        None => out.push(0),
        Some(requirements) => {
            out.push(1);
            write_varint(out, requirements.len() as i32);
            for ingredient in requirements {
                write_holder_set(out, ingredient);
            }
        }
    }
}

fn read_display_entry(reader: &mut Reader<'_>) -> Result<RecipeDisplayEntry, CodecError> {
    let id = reader.varint()?;
    if id < 0 {
        return Err(CodecError::OutOfRange(
            "recipe_display_id_index",
            i64::from(id),
        ));
    }
    let display = read_recipe_display(reader)?;
    let group = read_optional_varint(reader)?;
    let category = reader.varint()?;
    if !(0..CATEGORY_COUNT).contains(&category) {
        return Err(CodecError::OutOfRange(
            "recipe_book_category",
            i64::from(category),
        ));
    }
    let present = reader.bool()?;
    let crafting_requirements = if present {
        let count = reader.count(9)?;
        let mut requirements = Vec::with_capacity(count);
        for _ in 0..count {
            requirements.push(read_holder_set(reader)?);
        }
        Some(requirements)
    } else {
        None
    };
    Ok(RecipeDisplayEntry {
        id,
        display,
        group,
        category,
        crafting_requirements,
    })
}

/// 编码 `ClientboundUpdateRecipesPacket`（纯函数）。
#[must_use]
pub fn encode_update_recipes(packet: &UpdateRecipes) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(&mut out, packet.item_sets.len() as i32);
    for entry in &packet.item_sets {
        write_string(&mut out, &entry.key);
        write_varint(&mut out, entry.items.len() as i32);
        for item in &entry.items {
            write_varint(&mut out, *item as i32);
        }
    }
    write_varint(&mut out, packet.stonecutter_recipes.len() as i32);
    for entry in &packet.stonecutter_recipes {
        write_holder_set(&mut out, &entry.input);
        write_slot_display(&mut out, &entry.option_display);
    }
    out
}

/// 解码 `ClientboundUpdateRecipesPacket`；截断/尾随/越界均拒绝。
pub fn decode_update_recipes(bytes: &[u8]) -> Result<UpdateRecipes, CodecError> {
    let mut reader = Reader::new(bytes);
    let set_count = reader.count(4096)?;
    let mut item_sets = Vec::with_capacity(set_count.min(256));
    for _ in 0..set_count {
        let key = reader.identifier()?;
        let item_count = reader.count(MAX_COLLECTION_LEN)?;
        let mut items = Vec::with_capacity(item_count.min(1024));
        for _ in 0..item_count {
            let id = reader.varint()?;
            if id < 0 || (id as u32) > 65_535 {
                return Err(CodecError::OutOfRange("item_set_item_id", i64::from(id)));
            }
            items.push(id as u32);
        }
        item_sets.push(ItemSetEntry { key, items });
    }
    let stonecutter_count = reader.count(MAX_ENTRIES)?;
    let mut stonecutter_recipes = Vec::with_capacity(stonecutter_count.min(256));
    for _ in 0..stonecutter_count {
        let input = read_holder_set(&mut reader)?;
        let option_display = read_slot_display(&mut reader)?;
        stonecutter_recipes.push(StonecutterSelectableEntry {
            input,
            option_display,
        });
    }
    reader.finish()?;
    Ok(UpdateRecipes {
        item_sets,
        stonecutter_recipes,
    })
}

/// 编码 `ClientboundRecipeBookAddPacket`（纯函数）。
#[must_use]
pub fn encode_recipe_book_add(packet: &RecipeBookAdd) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(&mut out, packet.entries.len() as i32);
    for entry in &packet.entries {
        write_display_entry(&mut out, &entry.contents);
        out.push(entry.flags & (FLAG_NOTIFICATION | FLAG_HIGHLIGHT));
    }
    write_bool(&mut out, packet.replace);
    out
}

/// 解码 `ClientboundRecipeBookAddPacket`；截断/尾随/越界均拒绝。
pub fn decode_recipe_book_add(bytes: &[u8]) -> Result<RecipeBookAdd, CodecError> {
    let mut reader = Reader::new(bytes);
    let count = reader.count(MAX_ENTRIES)?;
    let mut entries = Vec::with_capacity(count.min(256));
    for _ in 0..count {
        let contents = read_display_entry(&mut reader)?;
        let flags = reader.u8()?;
        if flags & !(FLAG_NOTIFICATION | FLAG_HIGHLIGHT) != 0 {
            return Err(CodecError::OutOfRange("entry_flags", i64::from(flags)));
        }
        entries.push(RecipeBookAddEntry { contents, flags });
    }
    let replace = reader.bool()?;
    reader.finish()?;
    Ok(RecipeBookAdd { entries, replace })
}

/// 编码 `ClientboundRecipeBookSettingsPacket`（纯函数）。
#[must_use]
pub fn encode_recipe_book_settings(settings: &RecipeBookSettings) -> Vec<u8> {
    let mut out = Vec::new();
    for group in [
        settings.crafting,
        settings.furnace,
        settings.blast_furnace,
        settings.smoker,
    ] {
        write_bool(&mut out, group.open);
        write_bool(&mut out, group.filtering);
    }
    out
}

/// 解码 `ClientboundRecipeBookSettingsPacket`；严格 8 字节、布尔值 0/1。
pub fn decode_recipe_book_settings(bytes: &[u8]) -> Result<RecipeBookSettings, CodecError> {
    let mut reader = Reader::new(bytes);
    let read_group = |reader: &mut Reader<'_>| -> Result<TypeSettings, CodecError> {
        Ok(TypeSettings {
            open: reader.bool()?,
            filtering: reader.bool()?,
        })
    };
    let crafting = read_group(&mut reader)?;
    let furnace = read_group(&mut reader)?;
    let blast_furnace = read_group(&mut reader)?;
    let smoker = read_group(&mut reader)?;
    reader.finish()?;
    Ok(RecipeBookSettings {
        crafting,
        furnace,
        blast_furnace,
        smoker,
    })
}

/// 编码 `ServerboundPlaceRecipePacket`（纯函数）。
#[must_use]
pub fn encode_place_recipe(packet: &PlaceRecipePacket) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(&mut out, packet.container_id);
    write_varint(&mut out, packet.recipe_index);
    write_bool(&mut out, packet.use_max_items);
    out
}

/// 解码 `ServerboundPlaceRecipePacket`；严格拒绝截断/尾随/非法 VarInt。
pub fn decode_place_recipe(bytes: &[u8]) -> Result<PlaceRecipePacket, CodecError> {
    let mut reader = Reader::new(bytes);
    let container_id = reader.varint()?;
    if !(0..=255).contains(&container_id) {
        return Err(CodecError::OutOfRange(
            "container_id",
            i64::from(container_id),
        ));
    }
    let recipe_index = reader.varint()?;
    if recipe_index < 0 {
        return Err(CodecError::OutOfRange(
            "recipe_display_index",
            i64::from(recipe_index),
        ));
    }
    let use_max_items = reader.bool()?;
    reader.finish()?;
    Ok(PlaceRecipePacket {
        container_id,
        recipe_index,
        use_max_items,
    })
}

/// 编码 `ClientboundRecipeBookRemovePacket`（配方列表均为 `RecipeDisplayId.index`）。
#[must_use]
pub fn encode_recipe_book_remove(indices: &[i32]) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(&mut out, indices.len() as i32);
    for index in indices {
        write_varint(&mut out, *index);
    }
    out
}

/// 解码 `ClientboundRecipeBookRemovePacket`。
pub fn decode_recipe_book_remove(bytes: &[u8]) -> Result<Vec<i32>, CodecError> {
    let mut reader = Reader::new(bytes);
    let count = reader.count(MAX_ENTRIES)?;
    let mut indices = Vec::with_capacity(count.min(256));
    for _ in 0..count {
        let id = reader.varint()?;
        if id < 0 {
            return Err(CodecError::OutOfRange(
                "recipe_display_id_index",
                i64::from(id),
            ));
        }
        indices.push(id);
    }
    reader.finish()?;
    Ok(indices)
}
