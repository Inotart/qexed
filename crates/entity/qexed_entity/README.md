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
| `src/attribute.rs` | 手写 | `AttributeInstance`、`AttributeMap`、`AttributeModifier`/`AttributeOperation` |
| `src/damage.rs` | 手写 | `DamageInstance`、`DamageModifier` trait、`DamageResolver`、`DamageType` 标签辅助方法 |
| `src/behavior/` | 手写 | `EntityBehavior` trait（`tick`/`on_damage`/`on_death`/`ai_goals` 骨架）、`default_attributes(kind)` 族默认构造、`default_ai_goals`、`AiProfile` |
| `tests/registry.rs` | 手写 | 779 名称/ID 全量往返、26.4.1 抽样数值、属性构造、伤害修正、`--check` 无漂移 |

生成器永不写入 `src/attribute.rs`、`src/damage.rs`、`src/behavior/`、`tests/` 与 `README.md`。

## 权威数据源（只读）

- `crates/status/qexed_play_world/data/779/entity_types.tsv`：779 实体类型注册表顺序（163 条，`0..=162`）。`registry_779.gz` 仅包含 `block_states` / `items` / `biomes` / `heightmap_types`，因此实体注册表取自同目录的 `entity_types.tsv`，并在生成器中断言与 `crates/status/qexed_translate/data/official/26.4.1.json` 的 `entities` 列表完全一致。
- `joined-26.4.1.jar` 字节码（`tools/classfile.py` + `tools/vm.py` 内置的最小 JVM 符号解释器）：
  - `EntityTypes.<clinit>` / `EntityType$Builder` / `EntityDimensions`：类别、宽高、眼睛高度、`fireImmune`、`canSummon`、`canSerialize`、`clientTrackingRange`、`updateInterval`、`spawnDimensionsScale`、`immuneTo` 标签、实体 Java 类。
  - `Attributes.<clinit>` / `RangedAttribute`：40 个属性默认值、最小值、最大值、`setSyncable`、情绪。
  - `DefaultAttributes.<clinit>` 与各实体 `createAttributes()` / `createMobAttributes()` / `createLivingAttributes()` 等继承链方法：每个生物实体的精确属性初始值（`f64` 原样保留字节码常量，例如僵尸移速 `0.23000000417232513`）。
  - `data/minecraft/tags/entity_type/*.json`：展开嵌套 `#tag` 后得到 `burn_in_daylight`、`aquatic`、`undead`、`arthropod`、`illager`、`raiders`、`fall_damage_immune`、`can_equip_saddle` 等分类。
  - `data/minecraft/damage_type/*.json` + `data/minecraft/tags/damage_type/*.json`：51 个伤害类型及 38 个标签（`u64` 位集）。
- 英文/中文 Wiki ZIM 仅作为核对参考，生成器不解析 ZIM 文件。

## 重新生成

```bash
python crates/entity/qexed_entity/tools/gen_entities.py --apply
python crates/entity/qexed_entity/tools/gen_entities.py --check
python crates/entity/qexed_entity/tools/gen_entities.py --analyze
cargo check --manifest-path crates/entity/qexed_entity/Cargo.toml --all-targets
cargo test --manifest-path crates/entity/qexed_entity/Cargo.toml
```

生成器内 `sys.dont_write_bytecode = True`，运行不会产生 `__pycache__`；输出固定 LF。

## 核心 API

- `EntityKind`（163 变体，`#[repr(u16)]`，`0..=162`）与 `EntityTypeId(u16)` 强类型注册 ID：
  - `EntityKind::id/type_id/name/key/meta/from_name/from_id`、`EntityTypeId::from_id/from_kind/kind/name/meta/from_name`、`TryFrom<u16>`、`From<EntityKind>`。
  - `ENTITY_TYPE_NAMES`（无命名空间，按网络 ID 排序）、`ENTITY_TYPE_KEYS`（`minecraft:` 前缀）、`ENTITY_METAS`、`meta(kind)`、`meta_by_id(id)`、`meta_for_id(u16)`。
- `EntityMeta`：`category`、`width`/`height`/`eye_height`（`f32`）、`fixed_dimensions`、`fire_immune`、`summonable`、`serialize`、`can_spawn_far_from_player`、`allowed_in_peaceful`、`track_deltas`、`spawn_dimensions_scale`、`tracking_range`/`client_tracking_range`、`update_interval`（`NO_UPDATE_INTERVAL = 2_147_483_647`）、`has_update_interval`、`burns_in_daylight`、`immune_to`（如 `minecraft:default_immune_to` / `minecraft:wither_immune_to`）、`entity_class`、`max_health`、`has_attributes`、`ai_flags`。
  - 26.4.1 的 `EntityType` 只有单一 `clientTrackingRange` 字段，`tracking_range` 与 `client_tracking_range` 均暴露该值（前者为旧命名别名）。
- `AttributeKind`（40 个全属性枚举）、`AttributeMeta`、`ATTRIBUTE_NAMES`、`default_attribute_values(kind)`：
  - `AttributeInstance::new/with_base/base_value/set_base_value/sanitize/add_modifier/remove_modifier/clear_modifiers/value`；
  - `AttributeMap::from_entries/insert/get/get_mut/contains/value/base_value/set_base_value/len/is_empty/iter`。
- `DamageType`（51 个枚举，按 `data/minecraft/damage_type/*.json` 文件名排序）、`DamageTypeMeta`、`DamageType::has_flag/is_fire/is_projectile/is_explosion/is_fall/is_freezing/is_drowning/is_lightning/is_player_attack/bypasses_armor/bypasses_invulnerability/bypasses_cooldown/bypasses_effects/bypasses_enchantments/bypasses_resistance/bypasses_shield/bypasses_wolf_armor/damages_helmet/ignites_armor_stands/burns_armor_stands/always_hurts_ender_dragons`。
  - 修正接口：`DamageInstance`、`DamageModifier::modify_damage(&mut DamageInstance)`、`DamageResolver` 链式处理（支持取消与归零）。
- 手写行为层：
  - `EntityBehavior`：`kind`、`tick`、`on_damage`（`DamageResult::Continue/Cancel/ModifyAmount`）、`on_death`、`ai_goals`；`DefaultEntityBehavior` 为可编译的最小实现。
  - `default_attributes(kind) -> AttributeMap`：先按 `family_of(kind)` 构造族基线（`EntityFamily`），再叠加生成层该实体精确的 `DefaultAttributes` 值；非生物实体返回空表。
  - `family_of(kind)` / `family_default_attributes(family)`：按生成标志归类 `Undead/Arthropod/Illager/Raider/Boss/Hostile/Passive/Aquatic/Flying/Projectile/Minecart/Boat/Item/ExperienceOrb/Display/Player/Mount/NonLiving`。
  - `AiProfile` / `profile_for(kind)`：对生成 `ai_flags` 的强类型便捷查询；`default_ai_goals(kind)` 仅提供目标骨架。

## 覆盖率与已知取舍

- 实体：163/163，全部来自 779 `EntityTypes.<clinit>`；名称、ID、类别、尺寸、跟踪范围、更新间隔、燃烧、免疫标签、Java 类全部精确生成。
- 属性：40/40 属性元数据；94/163 实体具有 `DefaultAttributes` 供应器（26.4.1 中 69 个非 `LivingEntity` 实体无属性，`has_attributes == false`、`max_health == 0.0`、属性表为空）。
- 伤害类型：51/51 类型及 38/38 标签。
- AI 分类为**数据/字节码推导**：`living/mob/hostile/aggressive/passive` 来自类继承链（`LivingEntity/Mob/Monster/Enemy`）与 `MobCategory`、是否有 `attack_damage` 属性；`aquatic/undead/arthropod/illager/raider/tameable/mount/fall_damage_immune/burn_in_daylight` 来自实体标签；`projectile/minecart/boat/item/experience_orb/display` 来自 Java 类/包路径；`flying` 使用字节码常量标记（`FlyingMoveControl`/`FlyingPathNavigation`）加少量回退 ID（`bat/breeze/ender_dragon/ghast/phantom/vex/wither`）；`boss` 为策划常量集合（`ender_dragon/wither/warden`）。这些是静态分类元数据，不替代服务端 AI 目标实现。
- 实体 `attachments`（乘客/骑乘/命名牌偏移）与 `loot_table` 详情未进入 `EntityMeta`；`EntityType` 的 `immune_to` 标签、维度与主要布尔字段已覆盖。
- 未实现具体实体运行时行为/AI 目标/伤害结算公式（仅提供强类型接口与骨架），待业务接入时在 `src/behavior/` 扩展。
