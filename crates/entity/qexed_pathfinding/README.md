# qexed_pathfinding

Minecraft 26.4.1（协议 779）原版**路径寻找与实体 AI 目标选择基础**的独立 crate。
纯 Rust、同步、确定性、零异步、零 I/O；只读复用 `qexed_block` / `qexed_entity` 的静态事实，
不依赖 `qexed_world` 的生成实现，也不修改世界状态。**本次未接入生产路径**。

## 快速验证

```powershell
python crates/entity/qexed_pathfinding/tools/gen_pathfinding.py --check
cargo test -p qexed_pathfinding --offline
cargo clippy -p qexed_pathfinding --all-targets --offline -- -D warnings
```

重新生成数据（仅在 jar / 上游事实变化时执行）：

```powershell
python crates/entity/qexed_pathfinding/tools/gen_pathfinding.py --apply
```

`--apply` 同时写出 `data/779/{node_evaluator_rules,mob_goals,attributes}.json` 与
`src/generated/779/tables.rs`（生成文件，勿手改）；`--check` 逐字节比对全部 4 个文件，
任何漂移返回非零退出码。

## 依据来源

- 字节码：`crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar`
  - 26.4.1 中寻路类已迁移到 `net.minecraft.world.level.pathfinder.*`（不再是旧版 `world.entity.ai.pathing.*`）：
    `PathType`、`PathFinder`、`Node`、`Target`、`BinaryHeap`、`NodeEvaluator`、
    `WalkNodeEvaluator`、`SwimNodeEvaluator`、`AmphibiousNodeEvaluator`、`Path`
  - `net.minecraft.world.entity.ai.navigation.{PathNavigation,GroundPathNavigation,WaterBoundPathNavigation,AmphibiousPathNavigation}`
  - `net.minecraft.world.entity.ai.goal.{Goal,Goal$Flag,GoalSelector,WrappedGoal}` 与各类 `Goal` 构造器
  - `net.minecraft.world.entity.ai.attributes.Attributes` / `DefaultAttributes`
  - `net.minecraft.world.entity.Mob.getPathfindingMalus` / `createNavigation` / `createMobAttributes`
  - `net.minecraft.world.entity.LivingEntity.maxUpStep`（26.4.1 = `Attributes.STEP_HEIGHT`，默认 `0.6`）
  - `data/minecraft/tags/block/pathfinding/*.json` 等官方方块标签
- MC Wiki（2026-12 修订版）：
  - <https://minecraft.wiki/w/Mob_AI>（Goals、Pathfinding、Pathfinding penalties、Navigation、Path following、Pathfinding on land/in water）
  - <https://minecraft.wiki/w/Pathfinding>（重定向至 Mob / Mob_AI）
  - <https://minecraft.wiki/w/Attributes#Attribute_types>
- 只读复用：`qexed_entity`（`EntityTypeFacts`、`EntityKind`、`AttributeKind`、`EntityDimensions`）、
  `qexed_block`（`STATE_COUNT=37840`、`meta`、`collision_shape_boxes`、`BLOCK_NAMES`、官方标签）。

## 覆盖清单与逐项依据

### 1. 数据化生成（`tools/gen_pathfinding.py`）

| 产物 | 内容 | 依据 |
|---|---|---|
| `data/779/node_evaluator_rules.json` | 27 项 `PathType` 顺序/malus/标签、9 项 `pathfinding/*` 与 10 项额外方块标签展开、`PathFinder.FUDGING=1.5`、`WalkNodeEvaluator.DEFAULT_MOB_JUMP_HEIGHT=1.125`、`SPACE_BETWEEN_WALL_POSTS=0.5`、`PathNavigation` 卡住常量、`Goal$Flag` 4 项顺序、规则溯源字符串 | `PathType.<clinit>`、字段 `ConstantValue`、jar 标签 JSON、`Goal$Flag.<clinit>` |
| `data/779/attributes.json` | 40 项原版属性（default/min/max/syncable/description_id）+ 全生物 `movement_speed`/`jump_strength`/`step_height`/`follow_range` 覆盖 | `Attributes.<clinit>`、`DefaultAttributes.<clinit>` |
| `data/779/mob_goals.json` | 91 个生物（类链包含 `Mob`）的 `createNavigation` 类型、4 项导航属性、以及沿类链静态解码的 699 条 `GoalSelector.addGoal(priority, new Goal(...))`（含 selector 类别、priority、Goal 类名/粗分类、`EnumSet<Goal$Flag>` 互斥标志、来源类/方法） | 各生物 `createNavigation` / `registerGoals` / 辅助方法；各 Goal 构造器 `setFlags(EnumSet.of(...))` |
| `src/generated/779/tables.rs` | 上述 JSON 的编译期常量表（含 `MOB_PROFILES`、`MOB_GOALS`、`BLOCK_TAGS`、`path_type_by_ordinal`） | 由 `--apply` 同步产出 |

`--check` 校验 4 个文件；`tests/vanilla_pathfinding.rs` 另校验 Rust 常量表与 JSON 一致。

### 2. 节点可通行与代价（`src/node_evaluator.rs`）

| 项目 | 实现 | 字节码 / Wiki 依据 |
|---|---|---|
| `PathType` 27 项与 malus | `PATH_TYPE_MALUS`：`BLOCKED/POWDER_SNOW/FENCE/LAVA/UNPASSABLE_RAIL/DAMAGING/DOOR_WOOD_CLOSED/DOOR_IRON_CLOSED/LEAVES = -1`；`WATER/WATER_BORDER/FIRE_IN_NEIGHBOR/DAMAGING_IN_NEIGHBOR/STICKY = 8`；`FIRE = 16`；`BREACH/BIG_MOBS_CLOSE_TO_DANGER = 4`；其余 `0` | `PathType.<clinit>`；Wiki「Pathfinding penalties」 |
| 方块状态 → `PathType` | 按枚举顺序匹配 `PathType.isForState` 标签 → 熔岩 → `isBurningBlock`（FIRE/LAVA/MAGMA_BLOCK/点燃营火/LAVA_CAULDRON）→ 门（OPEN/木门/铁门）→ 栅栏/墙/关闭栅栏门 → `!isPathfindable(LAND)` → 水 → OPEN | `WalkNodeEvaluator.getPathTypeFromState`、`NodeEvaluator.isBurningBlock`、`BlockBehaviour.isPathfindable` |
| 位置 → `PathType` | `own != OPEN` 直接返回；否则由下方方块映射 `FIRE/DAMAGING/STICKY/ON_TOP_OF_POWDER_SNOW/DAMAGE_CAUTIOUS/ON_TOP_OF_DROP_DOWN`/OPEN，否则 3×3×3 `checkNeighbourBlocks` 产生 `DAMAGING_IN_NEIGHBOR/FIRE_IN_NEIGHBOR/WATER_BORDER/DAMAGE_CAUTIOUS/WALKABLE` | `WalkNodeEvaluator.getPathTypeStatic`、`checkNeighbourBlocks` |
| 台阶 / 跳跃 / 掉落 | `getFloorLevel` 取下方方块 `collision_shape_boxes` 的 Y 最大值；`floor(next) - floor(current) <= max(1.125, maxUpStep)`；`tryJumpOn` 递归抬升 + 窄实体头顶碰撞；`maxUpStep <= 0` 时允许从 OPEN 向下找地面 | `WalkNodeEvaluator.getFloorLevel`、`findAcceptedNode`、`tryJumpOn`、`tryFindFirstGroundNodeBelow` |
| 实心碰撞 / 门 / 栅栏 | `FENCE`、`DOOR_WOOD_CLOSED`、`DOOR_IRON_CLOSED` 需 `canReachWithoutCollision` 扫掠 AABB；`canWalkOverFences` 开关；实心全立方块不可通行 | `WalkNodeEvaluator.doesBlockHavePartialCollision`、`canReachWithoutCollision`、`hasCollisions` |
| 梯子 | 非碰撞方块 → `OPEN`（malus 0），+ `#climbable` 标签事实；**原版 `NodeEvaluator` 没有梯子专用节点代价**，攀爬由移动层处理 | `WalkNodeEvaluator.getPathTypeFromState`、`data/minecraft/tags/block/climbable.json` |
| 水 | 地面寻路 `WATER` malus 8、`WATER_BORDER` 8；`canFloat` 时按 `y + 0.5` 计算地板；`SwimNodeEvaluator` 6 邻域+水平对角、`WaterAnimal` 覆盖 `WATER=0`、海豚 `allowBreaching` | `WalkNodeEvaluator.getFloorLevel`、`SwimNodeEvaluator`、`WaterAnimal.<init>`、`WaterBoundPathNavigation.createPathFinder`；Wiki「Pathfinding in water」 |
| 两栖 | `AmphibiousNodeEvaluator.prepare` 将 `WATER→0`、`WALKABLE→6`、`WATER_BORDER→4`；额外 UP/DOWN 水节点；`prefersShallowSwimming` 对海平面下 10 格以下水节点 +1 | `AmphibiousNodeEvaluator.prepare` / `getNeighbors` / `getPathType` |
| 对角与切角 | 4 邻域先于 4 对角；两侧正交节点非空、未关闭、不高于当前节点、非 `WALKABLE_DOOR`；宽实体禁止穿过危险对角 | `WalkNodeEvaluator.getNeighbors`、`isDiagonalValid`、`isDiagonalNodeValid` |

### 3. A* 搜索与 `Path`（`src/path_finder.rs`、`src/path.rs`）

- 开放集按 `f` 最小堆（`BinaryHeap`），重复入堆以 `f` 与 `in_open_set` 去旧；
- `start.h = bestH(start)`（不含 FUDGING），扩展节点 `h = bestH(neighbour) * FUDGING(1.5)`，
  `g = parent.g + distance3D(parent, neighbour) + neighbour.costMalus`，
  `f = g + h`；`Target.updateBest` 按欧氏距离记录最近节点；
- 终止条件：所有目标 `distanceManhattan <= reachRange`（默认 1），或迭代数超过
  `(maxVisitedNodes * maxDistance * multiplier)`；
- 已到达目标按节点数最少择优，未到达目标按 `distToTarget` 再按节点数择优；
  因此 **`PathFinder::find_path` 在完全不可达时返回 `canReach()==false` 的最佳部分路径（原版行为）**；
  另提供 `find_reachable_path` 在 `canReach()==false` 时返回 `None`；
- `Path` 节点链、`canReach()`、`advance()`、`notStarted()`、`isDone()`、`truncateNodes()`、
  `replaceNode()`、`sameAs()`、`copy()`、`entityPosAtNode()`；
  `traverse()` 按 `followThePath` 的 `maxDistanceToWaypoint = max(0.75 - width/2, width/2)` 推进并线性插值。

依据：`PathFinder.findPath/getBestH/reconstructPath`、`Path.<init>/advance/getEntityPosAtNode/canReach`、
`PathNavigation.followThePath`；Wiki「Path following」。

### 4. Navigation（`src/navigation.rs`）

- `Ground` / `WaterBound` / `Amphibious` 对应 26.4.1 三个具体类；`Flying` / `WallClimber` 仅做数据分类；
- 移动速度来自 `EntityTypeFacts::attribute(AttributeKind::MovementSpeed)`，
  `effective_speed() = MovementSpeed * speedModifier`；
- `GroundPathNavigation.findSurfacePosition` 把空中目标下移到地表、把实心目标上移出实心列；
- `isStableDestination`：Ground 检查下方 `isSolidRender`（以 `is_opaque_full_cube` 近似）、
  WaterBound 检查目标自身非实心渲染、Amphibious 检查下方非空气；
- `tick()` 返回期望位置 `Vec3`，不直接写实体速度或触发 `MoveControl`。

依据：`PathNavigation.createPath/moveTo/tick/followThePath/isStableDestination`、
`GroundPathNavigation.findSurfacePosition`、`WaterBoundPathNavigation.getGroundY/getMaxVerticalDistanceToWaypoint`、
`AmphibiousPathNavigation`；Wiki「Navigation」「Attribute types: movement_speed」。

### 5. Goal / GoalSelector（`src/goal.rs`）

- `Goal` trait：`flags`、`canUse`（默认 `canContinueToUse`）、`isInterruptable`、`requiresUpdateEveryTick`、`start`、`stop`、`tick`；
- `GoalFlags` **仅 4 位：`MOVE`、`LOOK`、`JUMP`、`TARGET`**；
  26.4.1 `Goal$Flag.<clinit>` 已无 `UNOBSTRUCTED`（旧版标志，按字节码不臆造）；
- `GoalSelector.tick` 三阶段严格对应字节码：清理停止 → 按优先级与 `lockedFlags` 选择并 `start` → `tickRunningGoals(true)`；
  `WrappedGoal.canBeReplacedBy` = `isInterruptable() && candidate.priority < priority`；`NO_GOAL` 哨兵以“无锁”表示；
- `GoalSpec` + `SimpleGoal` 覆盖常见目标判定：`Wander`、`LookAt`、`MeleeAttack`、
  `FollowOwner`、`AvoidTarget`、`Water`；其余 175 类中未实现行为的目标以
  `DataOnly` 保留数据（优先级 / selector / 分类 / flags / 类名），不假装有行为；
- `GoalSelector::from_mob(entity, selector)` 直接把 `data/779/mob_goals.json` 的静态注册装配为可 tick 的 selector。

依据：`Goal.class`、`Goal$Flag.<clinit>`、`GoalSelector.tick`、`WrappedGoal.canBeReplacedBy`、
`RandomStrollGoal`、`LookAtPlayerGoal`、`MeleeAttackGoal`、`FollowOwnerGoal`、`AvoidEntityGoal`、`FloatGoal`；
Wiki「Goals / List of goals / Lists of mob goals」（如 Zombie 优先级表与生成数据逐项一致）。

### 明确未覆盖 / 有意简化

1. **Brain / Sensor / Memory / Activity 调度**：村民、axolotl 等使用 Brain 而非 GoalSelector 的生物
   （`mob_goals` 中 0 条 Goal 行）只提供导航与属性数据，不实现Brain。
2. **Goal 构造器参数**：生成器静态解码 `addGoal(priority, new Goal(...))` 与 `setFlags`，
   不解释每个 Goal 构造器的速度/距离/冷却实参；`GoalSpec` 中阈值（如 120 tick 漫步间隔、8 格注视距离、
   2 格近战距离、6/12 格跟随距离）为保守约定值，不是逐类反编译结果。
3. **完整实体碰撞 / 物理 / 战斗时序**：不实现 `MoveControl`、`LivingEntity.aiStep`、攻击冷却、
   击退、伤害、溺水、门交互、方块破坏（`ZombieAttackTurtleEggGoal` 等）。
4. **流体模拟 / 载具 / 骑乘 / 嗅探 / POI / 袭击 / 结构寻路**：未实现。
5. **Vanilla 哈希细节**：`Node.createHash(x,y,z)` 在字节码中不含 `y`（`nodes` 以该值的 `Int2ObjectMap`
   存储，存在 y 别名）；本 crate 完整保留 `vanilla_node_hash()` 供对照，但搜索节点表以 `(x,y,z)` 为键，
   避免 Rust 端 3D 路径被 y 别名吞掉。
6. `walked_distance` 在 A* 中所有邻居探测时都会更新（与 26.4.1 字节码一致），
   因此 `maxDistance` 剪枝可能与 `g` 最优路径不同；需要大范围绕行时可调大 `SearchConfig.max_distance`。
7. 少量 `PathType` 由 `BlockState` 标签直接驱动；`qexed_block` 仅导出部分标签，
   故生成器从 jar 直接展开官方 `pathfinding/*` 标签到 `BLOCK_TAGS`，未做额外臆造。

## 主会话接线点（后续）

`qexed_play_world::tick_living` 可按以下方式接入（本次不改动该文件）：

```rust
use qexed_pathfinding::{GoalContext, GoalSelector, GoalSelectorKind, PathNavigation};
use qexed_entity::EntityTypeFacts;

// 1. 只读世界视图：实现 qexed_pathfinding::PathWorldView::state_id(pos) -> u32
//    直接转发 qexed_world 的 BlockState::to_id()。
// 2. 每只 mob 持有：
//    navigation: PathNavigation<'_>（由 EntityTypeFacts::new(kind) 构造）
//    action_goals / target_goals: GoalSelector（由 GoalSelector::from_mob(kind, ...) 构造）
// 3. tick_living 中：
//    let ctx = GoalContext { pos, move_target, attack_target, owner_pos, avoid_target,
//                             in_water, on_ground, in_sun, tick, no_action_time };
//    let target_actions = target_goals.tick(&ctx);
//    let actions = action_goals.tick(&ctx);
//    for GoalAction::MoveTo(pos, speed) in actions {... navigation.move_to_pos(...); }
//    if let Some(wanted) = navigation.tick(pos, 1.0) { /* MoveControl.setWantedPosition */ }
```

## 测试证据

`tests/vanilla_pathfinding.rs`（17 项，全部通过）：

- `--check` 漂移校验、Rust 生成表与 3 份 JSON 一致性
- 平坦地面 A* 黄金向量：`[(0,1,0),(1,1,0),(2,1,0)]`、`g=2.0`、`canReach=true`、`distToTarget=1.0`
- 对角 A* 黄金向量：`[(0,1,0),(1,1,1),(2,1,2)]`、`g=2*sqrt(2)`
- 实心墙绕行；不可达部分路径 `canReach=false` / `find_reachable_path()==None`
- 1 格台阶可上 vs 2 格台阶受阻；梯子按 `OPEN` 处理
- 水代价绕行黄金向量 `g=11+2*sqrt(2)`；强制涉水黄金向量
  `[(0,1,1),(1,1,1),(2,1,1),(3,1,1)]`、`WATER/WATER_BORDER` 各 8、`g=27.0`
- `SwimNodeEvaluator` 水域寻路（`WATER` malus 覆盖为 0）
- `Path` 插值与 `advance`；`PathNavigation` 速度与地表目标
- `GoalSelector` 优先级、标志互斥、不可中断目标；6 类常见 Goal 判定
- zombie / skeleton / cow / cod / villager / drowned / dolphin 导航类型与
  `EntityTypeFacts::attribute(MovementSpeed)` 对照
