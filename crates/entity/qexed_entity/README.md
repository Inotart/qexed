# qexed_entity

独立的 Minecraft 26.4.1（协议 779）实体强类型静态层，与 `crates/block/qexed_block/` 同构。
本 crate 目前**不接入业务、未注册到根 `Cargo.toml`/`Cargo.lock`**，可单独构建与测试。

## 目录约定

| 目录/文件 | 归属 | 说明 |
|---|---|---|
| `src/generated/` | 生成器独占（DO NOT EDIT） | `tools/gen_entities.py --apply` 生成，`--check` 校验无漂移 |
| `src/generated/779/registry.rs` | 生成器独占 | `ENTITY_TYPE_NAMES`、`EntityKind`、`EntityTypeId`、`MobCategory`、`EntityMeta` 与 O(1) `meta()` 查询 |
| `src/generated/779/attributes.rs` | 生成器独占 | 40 个 26.4.1 `AttributeKind`、`AttributeMeta`（默认值/上下限/同步/情绪）、94 个生物实体的 `DefaultAttributes` 精确属性表 |
| `src/generated/779/ai.rs` | 生成器独占 | AI 分类位标志 `AI_FLAG_*`/`AiFlags`、`EntityKind` 判别宏 `is_*_kind!` |
| `src/generated/779/damage.rs` | 生成器独占 | 51 个 `DamageType`、元数据与 38 个伤害类型标签位 |
| `src/attribute.rs` | 手写 | `AttributeInstance`、`AttributeMap`、`AttributeModifier`/`AttributeOperation`，原版求值顺序与钳制 |
| `src/damage.rs` | 手写 | 38/38 标签辅助、`DamageSource` 查询、`CombatRules` 护甲/魔抗与吸收公式、修正链接口 |
| `src/facts.rs` | 手写 | `EntityTypeFacts` 事实查询门面、`EntityDimensions`、`EquipmentSlot` 布局 |
| `src/metadata.rs` | 手写 | 44 个 `EntityDataSerializerKind`、779 元数据槽位表与序列化契约 |
| `src/runtime.rs` | 手写 | `EntityRuntime` trait、`SimpleEntityRuntime`、`SpawnReason`/`MoveMode`/`SpawnRequest` |
| `src/behavior/` | 手写 | `EntityBehavior` trait（`tick`/`on_damage`/`on_death`/`ai_goals` 骨架）、`default_attributes(kind)` 族默认构造、`default_ai_goals`、`AiProfile` |
| `tests/registry.rs` | 手写 | 779 名称/ID 全量往返、26.4.1 抽样数值、属性构造、伤害修正、`--check` 无漂移 |
| `tests/entity_api.rs` | 手写 | 14 种代表实体事实、属性修饰器与护甲黄金向量、元数据槽位、运行时接口无 panic |

生成器永不写入 `src/attribute.rs`、`src/damage.rs`、`src/facts.rs`、`src/metadata.rs`、`src/runtime.rs`、`src/behavior/`、`tests/` 与 `README.md`。

## 权威数据源（只读）

- `crates/status/qexed_play_world/data/779/entity_types.tsv`：779 实体类型注册表顺序（163 条，`0..=162`）。`registry_779.gz` 仅包含 `block_states` / `items` / `biomes` / `heightmap_types`，因此实体注册表取自同目录的 `entity_types.tsv`，并在生成器中断言与 `crates/status/qexed_translate/data/official/26.4.1.json` 的 `entities` 列表完全一致。
- `joined-26.4.1.jar` 字节码（`tools/classfile.py` + `tools/vm.py` 内置的最小 JVM 符号解释器，以及 `javap -c -p` 核对）：
  - `EntityTypes.<clinit>` / `EntityType$Builder` / `EntityDimensions`：类别、宽高、眼睛高度、`fireImmune`、`canSummon`、`canSerialize`、`clientTrackingRange`、`updateInterval`、`spawnDimensionsScale`、`immuneTo` 标签、实体 Java 类。
  - `Attributes.<clinit>` / `RangedAttribute`：40 个属性默认值、最小值、最大值、`setSyncable`、情绪。
  - `DefaultAttributes.<clinit>` 与各实体 `createAttributes()` / `createMobAttributes()` / `createLivingAttributes()` 等继承链方法：每个生物实体的精确属性初始值（`f64` 原样保留字节码常量，例如僵尸移速 `0.23000000417232513`）。
  - `AttributeInstance#calculateValue` / `setBaseValue` 与 `RangedAttribute#sanitizeValue`：修饰器分组求值顺序、NaN 与上下限钳制。
  - `CombatRules#getDamageAfterAbsorb` / `getDamageAfterMagicAbsorb`、`LivingEntity#getDamageAfterArmorAbsorb` / `getDamageAfterMagicAbsorb` / `actuallyHurt` / `hurtServer`：护甲减免、抗性、附魔保护与伤害吸收顺序。
  - `DamageSource#isDirect` / `getFoodExhaustion` / `scalesWithDifficulty`、`DamageTypeTags`：26.4.1 伤害来源属性查询（无 `isMagic` 标签）。
  - `SynchedEntityData#defineId` / `ClassTreeIdRegistry#define` / `EntityDataSerializers.<clinit>` 与代表性实体 `<clinit>`：元数据槽位 ID 与网络序列化器 ID。
  - `EquipmentSlot.<clinit>`：8 个装备槽的 index / countLimit / id / serializedName。
  - `EntitySpawnReason` / `MoverType`：生成原因与移动来源枚举。
  - `data/minecraft/tags/entity_type/*.json`：展开嵌套 `#tag` 后得到 `burn_in_daylight`、`aquatic`、`undead`、`arthropod`、`illager`、`raiders`、`fall_damage_immune`、`can_equip_saddle` 等分类。
  - `data/minecraft/damage_type/*.json` + `data/minecraft/tags/damage_type/*.json`：51 个伤害类型及 38 个标签（`u64` 位集）。
- MC Wiki（Java 26.4.1）：`Entity`、`Attribute`（Operations / Applying modifiers）、`Damage`、`Health` 作为公式与术语核对；生成器不解析 Wiki 文件。

## 重新生成

```bash
python crates/entity/qexed_entity/tools/gen_entities.py --apply
python crates/entity/qexed_entity/tools/gen_entities.py --check
python crates/entity/qexed_entity/tools/gen_entities.py --analyze
cargo test -p qexed_entity --offline --locked
cargo clippy -p qexed_entity --all-targets --offline --locked -- -D warnings
```

生成器内 `sys.dont_write_bytecode = True`，运行不会产生 `__pycache__`；输出固定 LF。

## 核心 API

### 1. 实体类型事实（`generated/779/registry.rs` + `src/facts.rs`）

- `EntityKind`（163 变体，`#[repr(u16)]`，`0..=162`）与 `EntityTypeId(u16)` 强类型注册 ID：
  - `EntityKind::id/type_id/name/key/meta/from_name/from_id`、`EntityTypeId::from_id/from_kind/kind/name/meta/from_name`、`TryFrom<u16>`、`From<EntityKind>`。
  - `ENTITY_TYPE_NAMES`（无命名空间，按网络 ID 排序）、`ENTITY_TYPE_KEYS`（`minecraft:` 前缀）、`ENTITY_METAS`、`meta(kind)`、`meta_by_id(id)`、`meta_for_id(u16)`。
- `EntityMeta`：`category`、`width`/`height`/`eye_height`（`f32`）、`fixed_dimensions`、`fire_immune`、`summonable`、`serialize`、`can_spawn_far_from_player`、`allowed_in_peaceful`、`track_deltas`、`spawn_dimensions_scale`、`tracking_range`/`client_tracking_range`、`update_interval`（`NO_UPDATE_INTERVAL = 2_147_483_647`）、`has_update_interval`、`burns_in_daylight`、`immune_to`（如 `minecraft:default_immune_to` / `minecraft:wither_immune_to`）、`entity_class`、`max_health`、`has_attributes`、`ai_flags`。
  - 26.4.1 的 `EntityType` 只有单一 `clientTrackingRange` 字段，`tracking_range` 与 `client_tracking_range` 均暴露该值（前者为旧命名别名）。
- `EntityTypeFacts::new(kind)` 查询门面（全 `const`，除返回 `AttributeMap` 的方法）：
  - `kind/meta/name/key/id/type_id/entity_class`；
  - `spawn_group()/category()`（`MobCategory` 刷怪分组）、`dimensions()/width()/height()/eye_height()/fixed_dimensions()/spawn_dimensions_scale()`；
  - `max_health()`、`speed()`、`armor()`、`armor_toughness()`、`attack_damage()`、`follow_range()`、`attribute(kind)`、`default_attributes()`、`exact_attribute_entries()`；
  - `is_summonable()`（`canSummon`）、`is_serializable()`、`can_spawn_far_from_player()`、`is_allowed_in_peaceful()`、`is_fire_immune()`、`burns_in_daylight()`、`track_deltas()`、`tracking_range()`、`update_interval()`、`has_update_interval()`、`immune_to()`；
  - `is_rideable()` / `is_mount()`（`AI_FLAG_MOUNT`）、`carries_block_state()`（`BLOCK_STATE_CARRIERS`）、`is_living/mob/hostile/player/family/ai_flags/has_attributes`。
- `EquipmentSlot`（8 槽，按 `EquipmentSlot.<clinit>`）：`ordinal/index/count_limit/id/serialized_name/is_armor/can_increase_experience/by_name`；`NO_COUNT_LIMIT = 0`，`id` 序列为 `0, 0, 1, 2, 3, 4, 6, 7`（5 未使用）。

### 2. 属性系统（`generated/779/attributes.rs` + `src/attribute.rs`）

- `AttributeKind`（40 个全属性枚举）、`AttributeMeta`、`ATTRIBUTE_NAMES`、`default_attribute_values(kind)`。
- `AttributeOperation`：`ALL`、`id()`（0/1/2）、`name()`（`add_value` / `add_multiplied_base` / `add_multiplied_total`）、`from_name()`。
- `AttributeModifier`（record：id、amount、operation）：`new`、`is`。
- `AttributeInstance`：
  - `new/with_base/kind/base_value/set_base_value/sanitize`；
  - `add_modifier/remove_modifier/clear_modifiers/get_modifier/has_modifier/modifiers/modifiers_by_operation`；
  - `add_or_replace_permanent_modifier/add_or_update_transient_modifier/add_modifier_scoped/permanent_modifiers/transient_modifiers`（`AttributeModifierScope::Permanent | Transient`）；
  - `raw_value()`（钳制前的 `calculateValue`）、`value()`（钳制后的 `getValue`）、`replace_from()`。
  - 求值顺序严格对应 `AttributeInstance#calculateValue`：先汇总 `ADD_VALUE`，再以汇总后的值为基数逐条应用 `ADD_MULTIPLIED_BASE`，再逐条乘以 `(1 + amount)` 的 `ADD_MULTIPLIED_TOTAL`，最后 `RangedAttribute#sanitizeValue`（NaN → `minValue`，其余钳到 `[min, max]`）。
- `AttributeMap::from_entries/insert/get/get_mut/contains/value/base_value/set_base_value/len/is_empty/iter`。

### 3. 伤害来源、护甲与吸收（`generated/779/damage.rs` + `src/damage.rs`）

- `DamageType`（51 个枚举，按 `data/minecraft/damage_type/*.json` 文件名排序）、`DamageTypeMeta`、`DamageType::has_flag` + **38/38** 标签便捷方法（`is_fire/is_projectile/is_explosion/is_fall/is_freezing/is_drowning/is_lightning/is_player_attack/is_mace_smash/bypasses_armor/bypasses_invulnerability/bypasses_cooldown/bypasses_effects/bypasses_enchantments/bypasses_resistance/bypasses_shield/bypasses_wolf_armor/damages_helmet/ignites_armor_stands/burns_armor_stands/always_hurts_ender_dragons/wither_immune_to/witch_resistant_to/...`）。
- 26.4.1 **没有 `IS_MAGIC` 标签**：`magic` 是一个 `DamageType`，魔抗/附魔保护由 `bypasses_effects` / `bypasses_resistance` / `bypasses_enchantments` 控制。
- `DamageSource`：静态视图（damage_type、causing/direct attacker `EntityKind`、可选来源坐标），提供 `is_direct/food_exhaustion/scales_with_difficulty/meta/damage_type` 及全部标签查询代理；`DamageInstance::to_source()` 可转换。
- 原版公式（纯函数，无世界依赖）：
  - 常量 `COMBAT_BASE_ARMOR_TOUGHNESS = 2.0`、`COMBAT_ARMOR_DIVISOR = 4.0`、`COMBAT_MAX_ARMOR = 20.0`、`COMBAT_MIN_ARMOR_RATIO = 0.2`、`COMBAT_ARMOR_PROTECTION_DIVIDER = 25.0`、`RESISTANCE_BASE = 25.0`、`RESISTANCE_PER_LEVEL = 5.0`。
  - `damage_after_armor_absorb(damage, armor, toughness)` = `damage * (1 - clamp(damage - damage / (2 + armor / 4), 0.2 * damage, 20) / 25)`（Java `Math.clamp` 语义，toughness 在 26.4.1 该方法内未被读取）。
  - `damage_after_magic_absorb(damage, protection_factor)` = `damage * (1 - clamp(protection, 0, 20) / 25)`；`resistance_factor(amplifier)` = `(25 - (amplifier + 1) * 5) / 25`。
  - `compute_damage(&DamageCalculationInput)` 按 `LivingEntity#actuallyHurt` 顺序执行：NaN/Infinite → `f32::MAX`、负数 → 0 → 护甲（若非 `bypasses_armor`）→ 抗性（若非 `bypasses_effects`/`bypasses_resistance`）→ 附魔保护（若非 `bypasses_enchantments`）→ 伤害吸收。返回 `DamageCalculation { after_armor, after_magic, absorbed_by_absorption, health_damage, remaining_absorption }`。
- 修正接口：`DamageInstance`、`DamageModifier::modify_damage(&mut DamageInstance)`、`DamageResolver` 链式处理（支持取消与归零）。

### 4. 779 元数据槽位与序列化契约（`src/metadata.rs`）

- `EntityDataSerializerKind`：44 个网络序列化器 ID（`EntityDataSerializers.<clinit>` 注册顺序，`id()/from_id()`）。
- `MetadataSlot { id, owner, field, serializer }`：常量表 `ENTITY_BASE_SLOTS`（Entity 0..=7）、`LIVING_ENTITY_SLOTS`（8..=14）、`MOB_SLOTS`（15），以及 `slots_for(kind)` 中 11 种代表实体的完整字节码槽位表（Player/Zombie/Creeper/Enderman/Wither/EnderDragon/Villager/ArmorStand/Horse/Item/Tnt）；其余实体返回基类 8 槽。
- `MetadataValue` / `MetadataEntry` / `MetadataWriter` / `encode_entry` / `VecMetadataWriter`：描述 `(slot: VarInt, serializerId: VarInt, value)` 三元组编码契约（不含 `ClientboundSetEntityDataPacket` 的 `0xFF` 终止字节）；仅覆盖原始类型槽位，复杂序列化器（Component/ItemStack/VillagerData/...）由宿主实现。

### 5. 运行时接口（`src/runtime.rs` + `src/behavior/`）

- `EntityRuntime` trait：`kind/entity_id/position/velocity/attributes/health/is_dead/tick(&EntityTickContext)/move_by(Vec3, MoveMode)/damage(&DamageSource, f32) -> Result<f32, EntityRuntimeError>/metadata_snapshot() -> Vec<MetadataEntry>`。
- `SimpleEntityRuntime`：无物理的契约参考实现；`spawn(SpawnRequest, entity_id)` 构造默认属性与生命，`tick` 记录 tick/on_ground，`move_by` 直接累加位置，`damage` 调用 `compute_damage` 并同步 `DATA_HEALTH_ID`，`metadata_snapshot` 输出原始类型槽位（含宿主追加条目）。
- `SpawnReason`（19 个 `EntitySpawnReason` 变体）、`MoveMode`（5 个 `MoverType` 变体）、`SpawnRequest`、`Vec3`。
- `EntityBehavior`：`kind`、`tick`、`on_damage`（`DamageResult::Continue/Cancel/ModifyAmount`）、`on_death`、`ai_goals`；`DefaultEntityBehavior` 为可编译的最小实现。
- `default_attributes(kind) -> AttributeMap`：先按 `family_of(kind)` 构造族基线（`EntityFamily`），再叠加生成层该实体精确的 `DefaultAttributes` 值；非生物实体返回空表。
- `family_of(kind)` / `family_default_attributes(family)`：按生成标志归类 `Undead/Arthropod/Illager/Raider/Boss/Hostile/Passive/Aquatic/Flying/Projectile/Minecart/Boat/Item/ExperienceOrb/Display/Player/Mount/NonLiving`。
- `AiProfile` / `profile_for(kind)`：对生成 `ai_flags` 的强类型便捷查询；`default_ai_goals(kind)` 仅提供目标骨架。

## 覆盖率与已知取舍

- 实体：163/163，全部来自 779 `EntityTypes.<clinit>`；名称、ID、类别、尺寸、跟踪范围、更新间隔、燃烧、免疫标签、Java 类全部精确生成。
- 属性：40/40 属性元数据；94/163 实体具有 `DefaultAttributes` 供应器（26.4.1 中 69 个非 `LivingEntity` 实体无属性，`has_attributes == false`、`max_health == 0.0`、属性表为空）。
- 伤害类型：51/51 类型及 38/38 标签；44/44 元数据序列化器 ID。
- 「有方块实体」说明：原版 `BlockEntity` 与 `Entity` 属于不同类体系，`EntityType` **没有** `hasBlockEntity` 字段。本 crate 用字节码可证的 `BLOCK_STATE_CARRIERS` / `EntityTypeFacts::carries_block_state()` 表示「携带 `BlockState` 的实体」（`BlockDisplay`、`FallingBlock` 即 `FallingBlockEntity`、`Tnt` 即 `PrimedTnt`），不臆造方块实体映射。
- 元数据槽位仅静态列出 11 种代表实体的完整继承链；其余实体只保证 `Entity` 基类 0..=7 槽，子类槽位由宿主按其 Java 类 `<clinit>` 注册。
- AI 分类为**数据/字节码推导**：`living/mob/hostile/aggressive/passive` 来自类继承链（`LivingEntity/Mob/Monster/Enemy`）与 `MobCategory`、是否有 `attack_damage` 属性；`aquatic/undead/arthropod/illager/raider/tameable/mount/fall_damage_immune/burn_in_daylight` 来自实体标签；`projectile/minecart/boat/item/experience_orb/display` 来自 Java 类/包路径；`flying` 使用字节码常量标记（`FlyingMoveControl`/`FlyingPathNavigation`）加少量回退 ID（`bat/breeze/ender_dragon/ghast/phantom/vex/wither`）；`boss` 为策划常量集合（`ender_dragon/wither/warden`）。这些是静态分类元数据，不替代服务端 AI 目标实现。
- 实体 `attachments`（乘客/骑乘/命名牌偏移）与 `loot_table` 详情未进入 `EntityMeta`；`EntityType` 的 `immune_to` 标签、维度与主要布尔字段已覆盖。
- **限制：本 crate 不是完整实体 AI / 物理 / 战斗模拟。** `SimpleEntityRuntime` 只实现接口契约（位置累加、tick 计数、静态伤害公式与生命扣减），不含碰撞箱求解、重力/阻力、寻路、目标选择、击退、无敌计时、附魔/药水效果、护甲耐久、方块互动或世界持久化。原版公式也仅覆盖护甲/抗性/附魔保护/吸收；武器暴击、难度缩放、盾牌格挡、末影龙头部倍率等由宿主按具体场景实现。

## 字节码核对修正记录

相对初版手写层，依据 `joined-26.4.1.jar` 与 MC Wiki 做了三处最小修正：

1. `AttributeInstance#calculateValue`：`ADD_MULTIPLIED_BASE` 乘的是 **`ADD_VALUE` 之后的值**（`base + sum(ADD_VALUE)`），而非原始 `baseValue`；组合黄金向量由错误的 `(10 + 4 + 10×0.5)×1.25 = 23.75` 修正为 `((10 + 4)×(1 + 0.5))×1.25 = 26.25`。
2. `RangedAttribute#sanitizeValue`：NaN 返回 **`minValue`**（而非 `defaultValue`）；`AttributeInstance#setBaseValue` 原版不钳制，钳制发生在 `getValue()`，故 `base_value()` 保留原值、`value()` 执行钳制。
3. `CombatRules#getDamageAfterAbsorb`：`Math.clamp` 采用 Java 顺序 `min(max(v, min), max)`（避免 Rust `f32::clamp` 在 `0.2×damage > 20` 时 panic）；`armor_toughness` 在 26.4.1 该方法中未被读取。
