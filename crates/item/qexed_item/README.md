# qexed_item

独立的 Minecraft 26.4.1（协议 779）物品强类型静态数据与行为层，与 `crates/block/qexed_block/` 同构。零运行时依赖（仅 dev 依赖 `flate2`），不接入任何业务 crate。

## 目录约定

| 目录/文件 | 归属 | 说明 |
|---|---|---|
| `src/generated/` | 生成器独占（DO NOT EDIT） | `tools/gen_items.py --apply` 生成，`--check` 校验无漂移 |
| `src/components.rs` | 手写 | `DataComponentType` 强类型组件值、`ComponentValue`、`ItemComponents`、`ResourceId` / `TextComponent` 等（43 个强类型标记 + `Other` 兜底） |
| `src/item.rs` | 手写 | `ItemFacts` / `facts()`：物品静态事实查询与默认组件构造 |
| `src/stack.rs` | 手写 | `ItemStack`：补丁/默认值语义、类型安全组件读写、耐久条与合并/匹配 |
| `src/behavior/` | 手写 | 扩展点：堆叠、耐久、工具速度/伤害、食物、护甲与属性修饰、附魔与伤害/保护、物品使用钩子 |
| `src/net.rs` | 手写 | 779 组件网络 ID、补丁条目与 `validateStrict` 校验入口 |
| `tests/registry.rs` | 手写 | 全量 1686 物品往返、原版抽样校验、组件 roundtrip、`--check` 无漂移 |
| `tests/item_api.rs` | 手写 | 16 种代表性物品事实、组件存在性 vs 默认值、耐久/附魔/食物/使用/网络校验黄金向量 |
| `tools/gen_items.py` | 生成器 | 组合 779 登记表 + 官方 26.4.1 数据 + jar 内数据生成静态表 |
| `tools/ItemDump.java` | 生成器辅助 | 由 `gen_items.py` 临时编译执行，从官方 26.4.1 运行时类提取物品默认组件事实 |

## 生成器用法

生成器需要一个 **JDK 25+**（`javac`/`java`，用于运行 `ItemDump.java` 引导 26.4.1 原版类；会自动搜索 `JAVA_HOME`、`~/.jdks/*`、`~/.gradle/jdks/*` 等位置）：

```bash
python crates/item/qexed_item/tools/gen_items.py --apply     # 重新生成 src/generated/
python crates/item/qexed_item/tools/gen_items.py --check     # 校验无漂移（有漂移退出码 1）
python crates/item/qexed_item/tools/gen_items.py --analyze   # 打印提取统计
cargo test -p qexed_item --offline --locked
cargo clippy -p qexed_item --all-targets --offline --locked -- -D warnings
```

生成器不依赖任何手写行为文件，手写层永不覆盖生成层；`gen_items.py` 运行结束会清理 `tools/__pycache__`。

权威只读数据源：

- `crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar`：官方 `Item` / `ItemStack` / `DataComponents` / `EnchantmentHelper` / `CombatRules` / `ItemAttributeModifiers` / `Consumable` / `RemoveBinomial` 等字节码及 `data/minecraft/enchantment/*.json`
- `crates/status/qexed_play_world/data/779/registry_779.gz`：1686 条物品 ID / 名称 / 方块状态 ID
- `crates/status/qexed_translate/data/official/26.4.1.json`：物品顺序、123 个 `data_component_type`、40 个 `attributes`、48 个 `potions`、14 个 `creative_mode_tab` 等注册表顺序
- MC Wiki（Java 26.4.1）：Data component format、Item、Enchanting、Durability、Food

## 生成层内容

- `779/registry.rs`：`ItemKind`（1686 变体）、`ITEM_NAMES`、`ITEM_BLOCK_STATE`、`ITEM_KINDS`、`Air`、`from_id` / `from_name` / `block_state_id`
- `779/enums.rs`：`Rarity`、`ItemClass`、`EquipmentSlot`、`EquipmentSlotGroup`、`AttributeKind`（40）、`AttributeOperation`、`AttributeDisplayKind`、`ItemUseAnimation`、`CreativeTab`（14）、`PotionKind`（48）、`EnchantmentKind`（43）、`BlockTag`（318）、`ItemTag`（241）、`DamageTypeTag`（38）、`EntityTypeTag`（53）
- `779/components.rs`：`DataComponentType`（123 个官方组件类型，`protocol_id` / `as_str` / `from_name` / `from_id`）
- `779/meta.rs`：`ItemMeta` 及嵌套事实结构、`ITEM_META` 常量表与 `meta()` / `meta_by_id()` / `fuel_ticks()`

## 强类型组件/状态层

- `DataComponentType` 枚举与官方 123 组件注册表逐一对应；`ComponentValue` 有 43 个强类型变体 + `Other { kind, payload }` 兜底（无字符串属性键）
- `DataComponent` 标记 trait 覆盖全部 43 个强类型变体，`ItemComponents` 提供 `set::<T>` / `get_typed::<T>` / `remove_typed::<T>` / `merge_from` 及每个组件的直接 getter/setter
- `ItemStack` 区分 **显式补丁** 与 **默认值**：
  - 补丁层（vanilla `DataComponentPatch` / `ItemStack#hasNonDefault`）：`get::<T>`、`has_non_default`、`set::<T>`、`set_component`、`remove::<T>`、`remove_component`、`merge_components`、`reset_components`
  - 有效层（vanilla `DataComponentGetter#get` / `getOrDefault`，`prototype + patch`）：`has_component`、`get_component`、`default_component`、`get_or_default::<T>`、`global_default_component`
  - 常见便捷访问：`custom_name` / `lore` / `custom_model_data` / `tooltip_display` / `enchantments` / `stored_enchantments` / `food` / `attribute_modifiers` / `blocks_attacks` / `damage_resistant` / `rarity` / `effective_rarity` / `has_foil` / `custom_data` / `use_remainder` 等
  - 缓存的 `damage` 字段与 `minecraft:damage` 组件双向同步；提供 `is_stackable` / `next_damage_will_break` / `remaining_durability` / `durability_bar_visible` / `durability_bar_width` / `durability_bar_color` / `is_same_item` / `matches`

## 静态事实与行为扩展点

- `item.rs`：`ItemFacts` / `facts()` 提供 `max_stack_size`、`max_damage`、`default_components`、`default_component`、`food`、`consumable`、`tool`、`default_mining_speed`、`damage_per_block`、`weapon`、`armor_attributes`、`equipment_slot`、`equippable`、`rarity`、`enchantability`、`is_enchantable`、`is_stackable`、`burn_ticks` / `fuel_speed_multiplier`、`is_fire_resistant`、`damage_resistant_tags`、`is_glider`、`has_death_protection`、`blocks_attacks`、`use_remainder`、`use_cooldown`、`component_count` 等
- `behavior::stacking`：`can_merge`、`merge_stacks`、`max_stack_size`
- `behavior::durability`：`damage_item`、`damage_item_with_unbreaking`（26.4.1 `unbreaking.json` 概率）、`damage_item_with_unbreaking_rolls`（逐点二项消除）、`break_item`
- `behavior::tool`：`BlockTarget`、`mining_speed`、`mining_speed_with_enchantments`、`correct_for_drops`、`weapon_durability_damage`、`attack_damage`
- `behavior::food`：`food_properties`、`can_eat`、`eat`（饱和度按 `FoodData#add` 夹紧到新饥饿值）、`nutrition`、`saturation`
- `behavior::armor`：`ArmorAttributes`、`armor_attributes`、`attribute_modifier_entries`、`attribute_modifier_total`、`compute_attribute_modifiers`（`ItemAttributeModifiers#compute` 顺序语义）、`equipment_slot`、`is_armor`、`slot_group`、`slot_matches_group`、`modifiers_for_group`、`modifiers_for_slot`
- `behavior::enchantment`：`EnchantmentModifier`、`ComponentEnchantments`、`NoEnchantments`、`enchantment_component`（附魔书用 `stored_enchantments`）、`can_store_enchantments`、`enchantment_levels`、`is_enchanted`、`is_enchantable`、`unbreaking_remove_chance`、`protection_bonus`、`damage_protection`、`equipment_damage_protection`、`magic_damage_multiplier`、`armor_damage_multiplier`、`efficiency_bonus`、`sharpness_bonus`、`undead_bonus`、`power_bonus`
- `behavior::usage`：`UseAction`、`UseOnAction`、`UseOutcome`、`InteractionKind`、`use_action`、`use_duration_ticks`、`use_animation`、`static_use_item`、`static_use_on_block`、`can_destroy_block_in_creative`、`finish_using`、`ItemUseHandler` / `StaticItemUse`
- `net.rs`：123 个组件 ID 查询（`component_id` / `component_by_id` / `component_ids`）、`ComponentPatchEntry`、`patch_entries` / `apply_patch_entries`、`validate_entry` / `validate_patch_entries` / `validate_stack`（对应 `ItemStack#validateStrict`）

### 26.4.1 字节码依据要点

- `ArmorItem` / `DiggerItem` 类在 26.4.1 jar 中已不存在，护甲与工具数值完全来自 `equippable` / `tool` / `attribute_modifiers` / `enchantable` 数据组件。
- `Item#use` 决策链：`CONSUMABLE` → `EQUIPPABLE#swappable` → `BLOCKS_ATTACKS` → `KINETIC_WEAPON` → `PASS`；`Item#useOn` 由 `BLOCK_TRANSFORMER` 驱动。
- `Item#getUseDuration`：`Consumable#consumeTicks = (int)(consumeSeconds * 20)`；阻挡/动能武器为 72000。
- `ItemStack#getRarity`：附魔时 `Common/Uncommon → Rare`，`Rare/Epic → Epic`；`Item#isFoil` 为 `stack.isEnchanted()`，可由 `enchantment_glint_override` 覆盖。
- `Unbreaking`（`unbreaking.json` + `RemoveBinomial#process`）：非盔甲消除概率 `level / (level + 1)`，盔甲 `2*level / (5*level + 5)`。
- `CombatRules#getDamageAfterAbsorb` / `getDamageAfterMagicAbsorb`：护甲与附魔保护乘数已提供纯函数入口。
- `DataComponents.COMMON_ITEM_COMPONENTS` 与 `Item$Properties` 给出全局/物品默认组件；`ItemStack.validateStrict` 禁止 `max_damage` 与 `max_stack_size > 1` 并存、超堆数量、已损坏栈。

## 已知未覆盖/取舍

- **不是完整容器/合成/附魔运行时**：`ContainerComponent` 仅保存槽位快照，不提供容器读写会话；`EnchantmentModifier` 为扩展接口，附魔表随机抽取与铁砧逻辑不在本 crate；`ItemUseHandler` 只给出静态决策与消耗入口，不含世界/玩家/方块交互执行。
- 未实现协议 779 线格式的字节级 NBT / `RegistryFriendlyByteBuf` 编解码；`net.rs` 仅提供组件 ID、补丁条目与校验入口供协议层对接 `ItemStackPayload`。
- `creative_tab` 字段已生成类型与字段，但当前值均为 `None`：26.4.1 创造模式标签页内容由 `CreativeModeTabs` 运行时生成器构造，需要完整标签/数据包上下文，尚未做逐物品标签页归属提取。
- `Consumable` 组件的 `on_consume_effects`、`PotionContents` 自定义效果仅在组件层建模了常用强类型字段；`CustomData` / `BlockEntityData` 的 NBT 负载为不透明字节，不提供 NBT 编解码。
- `ItemMeta.attribute_modifiers` 的 `display = override` 文本未从默认数据提取（原版默认物品无 override 显示）；组件层已支持 `AttributeDisplay::Override(TextComponent)`。
- `default_component` 不重建 `item_name` 的可翻译文本与 `item_model` 的资源键默认值；`ComponentValue::Other` 负载由协议层编解码校验。
