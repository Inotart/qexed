# qexed_item

独立的 Minecraft 26.4.1（协议 779）物品强类型静态数据与行为层，与 `crates/block/qexed_block/` 同构。不接入任何业务 crate，也未注册到根 workspace。

## 目录约定

| 目录/文件 | 归属 | 说明 |
|---|---|---|
| `src/generated/` | 生成器独占（DO NOT EDIT） | `tools/gen_items.py --apply` 生成，`--check` 校验无漂移 |
| `src/components.rs` | 手写 | `DataComponentType` 强类型组件值、`ComponentValue`、`ItemComponents`、`ResourceId` / `TextComponent` 等 |
| `src/stack.rs` | 手写 | `ItemStack`（item id / count / damage / components） |
| `src/behavior/` | 手写 | 扩展点：堆叠合并、耐久消耗、工具速度与伤害、食物结算、盔甲属性、附魔修正接口 |
| `tests/registry.rs` | 手写 | 全量 1686 物品往返、原版抽样校验、组件 roundtrip、`--check` 无漂移 |
| `tools/gen_items.py` | 生成器 | 组合 779 登记表 + 官方 26.4.1 数据 + jar 内数据生成静态表 |
| `tools/ItemDump.java` | 生成器辅助 | 由 `gen_items.py` 临时编译执行，从官方 26.4.1 运行时类提取物品默认组件事实 |

## 生成器用法

生成器需要一个 **JDK 25+**（`javac`/`java`，用于运行 `ItemDump.java` 引导 26.4.1 原版类；会自动搜索 `JAVA_HOME`、`~/.jdks/*`、`~/.gradle/jdks/*` 等位置）：

```bash
python crates/item/qexed_item/tools/gen_items.py --apply     # 重新生成 src/generated/
python crates/item/qexed_item/tools/gen_items.py --check     # 校验无漂移（有漂移退出码 1）
python crates/item/qexed_item/tools/gen_items.py --analyze   # 打印提取统计
cargo check --manifest-path crates/item/qexed_item/Cargo.toml --all-targets
cargo test --manifest-path crates/item/qexed_item/Cargo.toml
```

生成器不依赖任何手写行为文件，手写层永不覆盖生成层；`gen_items.py` 运行结束会清理 `tools/__pycache__`。

权威只读数据源：

- `crates/status/qexed_play_world/data/779/registry_779.gz`：1686 条物品 ID / 名称 / 方块状态 ID
- `crates/status/qexed_translate/data/official/26.4.1.json`：物品顺序、123 个 `data_component_type`、40 个 `attributes`、48 个 `potions`、14 个 `creative_mode_tab` 等注册表顺序
- `joined-26.4.1.jar`：`ItemDump.java` 引导 26.4.1 原版 `Items` 初始化后的默认组件；另直接读取 `data/minecraft/enchantment/*.json`、`data/minecraft/context_int_provider/cooking/*.json`、`data/minecraft/tags/{block,item,damage_type,entity_type}/**`

## 生成层内容

- `779/registry.rs`：`ItemKind`（1686 变体）、`ITEM_NAMES`、`ITEM_BLOCK_STATE`、`ITEM_KINDS`、`Air`、`from_id` / `from_name` / `block_state_id`
- `779/enums.rs`：`Rarity`、`ItemClass`、`EquipmentSlot`、`EquipmentSlotGroup`、`AttributeKind`（40）、`AttributeOperation`、`AttributeDisplayKind`、`ItemUseAnimation`、`CreativeTab`（14）、`PotionKind`（48）、`EnchantmentKind`（43）、`BlockTag`（318）、`ItemTag`（241）、`DamageTypeTag`（38）、`EntityTypeTag`（53）
- `779/components.rs`：`DataComponentType`（123 个官方组件类型，`protocol_id` / `as_str` / `from_name` / `from_id`）
- `779/meta.rs`：`ItemMeta` 及嵌套 `FoodMeta`、`ConsumableMeta`、`ToolMeta` / `ToolRuleMeta` / `BlockSetMeta`、`WeaponMeta`、`EquippableMeta` / `EntitySetMeta`、`AttributeModifierMeta`、`ArmorMeta`、`RepairableMeta`、`UseRemainderMeta`、`BlocksAttacksMeta`；`ITEM_META` 常量表与 `meta()` / `meta_by_id()` / `fuel_ticks()`

`ItemMeta` 字段：`id`、`class`、`stack_size`、`max_damage`、`rarity`、`fire_resistant`、`damage_resistant_tags`、`food`（营养/饱和度/可随时食用）、`consumable`、`tool`（规则、默认挖掘速度、每方块耐久、创造破坏）、`weapon`、`equippable`（槽位/音效/装备资产/实体标签等）、`equip_slot`、`armor`（防御/韧性/击退抗性）、`attribute_modifiers`、`fuel_ticks` / `fuel_speed_multiplier`、`block_state_id`、`creative_tab`、`repair_cost`、`enchantability`、`repairable`、`glider`、`death_protection`、`stored_enchantments`、`enchantment_glint_override`、`use_remainder`、`use_cooldown_*`、`blocks_attacks`、`has_potion_contents`、`instrument`、`jukebox_song`、`component_count`。

## 强类型组件/状态层

- `DataComponentType` 枚举由官方 123 组件注册表生成（如 `MaxStackSize`、`Food`、`Tool`、`Weapon`、`Equippable`、`Enchantments`、`StoredEnchantments`、`CustomName`、`Lore`、`Damage`、`Unbreakable`、`AttributeModifiers`、`BlockEntityData`、`Container`、`BlockState`、`PotionContents`、`CookingFuel` 等）
- `ComponentValue` 为 44 个强类型变体（其余非常用组件可用 `Other { kind: DataComponentType, payload }` 兜底，仍由枚举定位，无字符串属性键）
- `ItemComponents` 为 `DataComponentType -> ComponentValue` 的强类型 patch map，提供 `set::<T>` / `get_typed::<T>` / `remove_typed::<T>` 泛型接口与常用组件的直接 getter/setter；内部不拼接字符串属性
- `ItemStack` 保存 `ItemKind`、`count`、`damage`、`ItemComponents`，提供 `split` / `shrink` / `max_stack_size` / `max_damage` / `is_broken` 等

## 手写行为扩展点（`src/behavior/`）

- `stacking`：`can_merge`、`merge_stacks`、`max_stack_size`
- `durability`：`damage_item`、`damage_item_with_unbreaking`（`EnchantmentModifier` 接口）、`DamageResult`
- `tool`：`BlockTarget` trait、`mining_speed` / `mining_speed_with_enchantments`（效率附魔）、`correct_for_drops`、`weapon_durability_damage`、`attack_damage`（属性修饰符 + 锋利）
- `food`：`food_properties`、`can_eat`、`eat`（营养/饱和度结算与 `use_remainder` 转换）、`nutrition` / `saturation`
- `armor`：`armor_attributes`、`attribute_modifier_total`、`equipment_slot`、`is_armor`
- `enchantment`：`EnchantmentModifier` 扩展 trait、`ComponentEnchantments`、`NoEnchantments`、`sharpness_bonus`

## 已知未覆盖/取舍

- `creative_tab` 字段已生成类型与字段，但当前值均为 `None`：26.4.1 创造模式标签页内容由 `CreativeModeTabs` 运行时生成器构造，需要完整标签/数据包上下文，尚未做逐物品标签页归属提取。
- `Consumable` 组件的 `on_consume_effects`、`PotionContents` 自定义效果仅在组件层建模了常用强类型字段；`CustomData` / `BlockEntityData` 的 NBT 负载为不透明字节，不提供 NBT 编解码。
- 未实现协议 779 线格式编解码（槽位/组件流编解码属于协议层后续接入）。
- `ItemMeta.attribute_modifiers` 的 `display = override` 文本未从默认数据提取（原版默认物品无 override 显示）；组件层已支持 `AttributeDisplay::Override(TextComponent)`。
