# qexed「万物皆插件」插件系统研究与设计草案

> 状态：研究/设计草案（2026-12-24），尚未落地实现。
> 目标：在 Rust 服务端 qexed 上实现「万物皆插件」，同时满足 5 个性能场景：
> 1) 同屏 1 万只僵尸（亿万僵尸） 2) Bukkit API 转译层 3) 自定义注册表
> 4) 批量计算（熔炉等） 5) 实体/方块/物品 AI 覆盖。

---

## 0. 结论先行（TL;DR）

1. **内核极小化 + 分层插件运行时**：内核只保留引导、插件宿主/生命周期、服务注册表、调度器（tick 阶段）、事件总线、注册表存储、配置/日志、连接与帧编解码；其余（status/login/configuration/play、协议转译、世界生成、区块流送、实体、方块实体、AI、命令、Bukkit 桥）全部是插件。原版玩法本身以「一等内置插件」实现。
2. **性能关键路径绝不做动态字符串/哈希查表，也不做逐实体 FFI 跨界**：热路径使用按 `RawId(u32)` 索引的扁平函数表 / 数据数组；插件热路径钩子以**批量切片（batch ABI）**调用，一次调用处理一个区域/一批实体。
3. **四级运行时**（按信任与性能分档）：
   - T0 静态 Rust 内置插件（编译期，零 FFI 开销）—— 内核周边、原版默认玩法、默认 AI。
   - T1 原生动态库插件（`abi_stable`/C ABI，受信任，纳秒级调用）—— 高性能第三方玩法。
   - T2 WASM 插件（wasmtime，沙箱，批量 ABI）—— 不受信任第三方、跨语言。
   - T3 JVM 插件（JNI 嵌入 OpenJDK，实现 `org.bukkit.*`）—— Bukkit 生态兼容层，定位为兼容路径而非 10k 实体热路径。
   - T4 脚本（Lua/Rhai）—— 配置/胶水/命令，不进热循环。
4. **实体规模靠数据导向 ECS + 区域并行 + 流场寻路 + LOD 错峰**：1 万僵尸 ≈ 1 MB 状态，单 tick 并行 AI/物理控制在预算内（8 核目标 AI+物理 ≤ 8–10 ms）；插件 AI 以「每区域每 tick 一次批量调用」进入，WASM 用线性内存零拷贝批量 ABI。
5. **批量计算靠调度轮 + 活跃集 + 按类型 SoA 批处理**：熔炉等方块实体按类型存储为紧凑数组，只遍历活跃/脏集合，按区域并行；插件以「整批切片处理器」替换默认实现，禁止逐物品回调。
6. **自定义注册表用稠密 RawId + 追加式稳定编号 + 快照 ArcSwap**：热路径 O(1) 数组索引；网络同步按协议代际生成（1.20.5+ `registry_data`，旧版走转译降级）；世界持久化用命名空间字符串键而非数字 ID。
7. **AI 覆盖用「行为槽 + 解析期拍平」**：`replace / wrap / add / disable` 在启用/重载时解析成扁平表（`Box<[BehaviorFn]>`，按实体/方块/物品 RawId 索引），tick 中零查找；支持数据驱动行为树 + 代码动作/感知器。
8. **落地路线**：先静态内置插件化（内核契约 + 注册表 + 调度 + ECS + 基准）→ Play 核心与 1 万僵尸压测 → WASM/原生 SDK → Bukkit 桥。每阶段带可量化验收门槛。

---

## 1. 现状盘点（对设计的约束）

| 模块 | 现状 | 对插件系统的影响 |
|---|---|---|
| `qexed_door` | TCP 入口、握手、按协议分流；每连接 `tokio::spawn` | 连接/IO 与逻辑 tick 解耦的天然入口；`handle_connection` 里的流程编排应变成内核 + 插件链 |
| `qexed_status/login/configuration` | 完整状态机 | 可作为第一批「内置插件」迁移对象 |
| `qexed_play` | 仅最小 `login` 帧 + 保持连接（无区块/实体/世界） | Play 核心（tick、ECS、注册表、区块流送）是插件系统第一个真正大客户 |
| `qexed_network` | `PacketStream`/`PacketSink`/`ConnectionState`；已有 `PacketTranslator` 钩子 | `PacketTranslator` 已是插件式扩展点（按连接注册）；可升级为「协议包插件」 |
| `qexed_translate` | 779 权威语义 + 54 协议转译链 | 每个协议代际的转译步骤可作为插件（版本包） |
| `qexed_world` | 独立世界生成 crate（`World`/`WorldGenerator`，区块 NBT、region） | 可作为内置「世界生成插件」接入，暴露 `ChunkSource` 服务 |
| `qexed_packet` / `_macros` / `_id_table` | 包结构定义器 + 54 协议包 ID 表 | 协议插件的数据基础；自定义注册表网络同步需复用版本表 |
| `qexed_config` / `qexed_toml` / `qexed_doc` | 配置/注释保留/schema | 插件配置与自动文档直接复用 |
| 依赖面 | 仅 `tokio/serde/bytes/...`；已有 `rustc-hash 2.1`、`smallvec 1.16`、`indexmap 2.15`、`hashbrown 0.17`、`tracing 0.1`；**无** rayon/ecs/wasmtime/jni 等 | 新依赖需逐步引入并记录；优先复用已有轻量依赖 |

关键判断：**目前还没有 tick 循环、ECS、实体、方块实体与注册表**，所以插件系统的内核契约现在设计，迁移成本最低；不要先写一个「Play 大单体」再拆。

---

## 2. 「万物皆插件」的边界

### 2.1 内核（Kernel，不可替换的最小集合）

- 引导与生命周期：配置加载、日志、插件发现/解析/依赖拓扑/启用/禁用/重载。
- 服务注册表：类型化服务（`Arc<dyn Trait>`），插件既提供也消费。
- 调度器：tick 阶段（phases）、系统注册、依赖/数据访问声明、并行执行器、任务与定时器（时间轮）。
- 事件总线：类型化事件、优先级、取消/修改语义、按需订阅（热事件批量形态）。
- 注册表存储：`Registry<T>`、命名空间键、RawId 分配、快照与网络同步钩子。
- 存储/资源：世界存档抽象、资源包/数据包加载（供 `qexed_world` 等使用）。
- 网络基座：`TcpListener`、`PacketStream`/`PacketSink`、连接状态、协议协商、帧编解码核心、每连接入/出站队列。

### 2.2 插件（Plugin）

- 流程插件：status / login / configuration / play 状态机。
- 协议插件：各协议代际转译包（`qexed_translate` 步骤、包 ID 映射、注册表网络编码）。
- 世界插件：世界生成（`qexed_world`）、区块流送、光照、存档。
- 模拟插件：实体系统、方块实体、方块更新、流体、红石、刷怪。
- 玩法插件：AI/行为、物品使用、合成/熔炉逻辑、命令、权限、聊天、经济。
- 兼容插件：Bukkit 桥（T3 JVM）、脚本宿主（T4）。
- 原版内容插件：默认方块/物品/实体/群系/配方注册与默认行为（T0）。

原则：**插件边界放在「粗粒度系统」或「批量接口」上**；任何「每实体每 tick 一次跨插件虚调用/FFI」的设计都视为性能缺陷。

---

## 3. 插件运行时分层

| 层级 | 形态 | 调用开销（量级） | 隔离/安全 | 热重载 | 适用 |
|---|---|---|---|---|---|
| T0 | 静态 Rust crate（编译进服务端，trait 注册） | 0（可内联/单态化） | 无（同进程、完全信任） | 重启；或按快照热切换状态 | 内核周边、原版默认玩法、默认 AI、性能基准 |
| T1 | 原生 `cdylib`（`abi_stable` / `stabby` / 手写 C ABI） | ~ns 级直接调用 | 无（同进程、受信任） | 困难（`dlclose` 泄漏；用代际+隔离/重启） | 高性能第三方玩法、自定义寻路/物理 |
| T2 | WASM（wasmtime；核心模块批量 ABI / 组件模型 WIT） | 简单函数 ~几十–几百 ns；组件模型更高 | 强（线性内存隔离、能力白名单、fuel/epoch 超时） | 容易（实例销毁重建，状态迁移钩子） | 不受信任第三方、跨语言扩展 |
| T3 | JVM（`jni` 嵌入 OpenJDK；Bukkit 桥） | JNI ~百 ns–µs；批量/直接缓冲可摊薄 | 弱（同进程；崩溃拖垮服务端，可选子进程隔离） | 插件类加载器卸载有限 | Bukkit/Spigot 生态兼容 |
| T4 | 脚本（Lua `mlua` / Rhai） | 数十–数百 ns/解释执行 | 中（沙箱/预算） | 容易 | 配置、命令、胶水逻辑，不进热循环 |

选型建议：
- **默认原版行为全部 T0**：保证基准与零开销；同时作为「插件接口的第一用户」，避免接口设计脱离实际。
- **热路径第三方**：优先 T1（可信）或 T2 批量 ABI（不可信）。给 T2 同时提供「核心 wasm 模块原始指针批量 ABI」（快）与「组件模型类型化接口」（冷路径/易用）。
- **Bukkit**：T3 只作为兼容层；文档明确「逐实体事件在 1 万规模下会慢」，靠事件兴趣过滤 + 批量查询 + 直接缓冲 + 每插件计时看门狗兜底。
- **禁止**在 tick 热循环里调用 T4 脚本或逐实体 T3 回调（除非插件显式选择并承担开销）。

---

## 4. 内核契约（草案）

### 4.1 插件清单与生命周期

```toml
# plugin.toml
id = "acme.zombies"
version = "1.0.0"
api = "0.1"                 # 内核插件 API 版本（语义化）
runtime = "wasm"            # static | native | wasm | jvm | script
entry = "acme_zombies.wasm"

[dependencies]
"qexed.vanilla" = "^0.1"

[provides]
services = ["acme.zombies.horde"]

[requires]
services = ["qexed.world", "qexed.entities"]

[capabilities]
registry.write = ["acme:zombie_type", "acme:block/*"]
fs.read = ["data/**"]
net = false
tick_budget_ms = 2.0        # 每 tick 预算（看门狗）
```

生命周期：`resolve（依赖拓扑） → load（实例化） → register（服务/注册表/系统/事件/命令） → enable → [tick…] → disable → unload`。失败回滚已注册项；禁用依赖方时先禁用依赖者（逆拓扑）。

### 4.2 服务注册表

```rust
pub trait Plugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), PluginError>;
    fn on_enable(&mut self, ctx: &mut PluginContext) -> Result<(), PluginError>;
    fn on_disable(&mut self, ctx: &mut PluginContext) -> Result<(), PluginError>;
}

// 类型化服务：按接口类型取用，无字符串键
ctx.provide::<dyn ChunkSource>(Arc::new(MyWorldGen::new()?))?;
let world: Arc<dyn WorldAccess> = ctx.require_service::<dyn WorldAccess>()?;
```

- 服务接口带 `api_version`，加载期校验兼容范围。
- 热路径拿到的是已解析的具体 `Arc<dyn Trait>`（或函数指针表），不在 tick 中查注册表。

### 4.3 调度器与 tick 阶段

```rust
pub enum Phase {
    NetworkIngest,   // 入站包解码 → 命令队列（IO 线程侧完成，tick 边界同步）
    PreTick,         // 时间/天气/全局状态
    Entities,        // 区域并行：感知/决策/移动/物理/伤害
    BlockTicks,      // 计划刻 + 活跃方块实体（按类型批处理）
    PostTick,        // 命令应用、生成/销毁、区块卸载
    Sync,            // 出站快照 → 每连接批量编码/压缩/发送
}
```

- 系统声明数据访问（读/写组件集、资源集），调度器自动并行化无冲突系统；有冲突保持声明顺序（Bevy 风格，但保持轻量）。
- **区域所有权**：每个区域（如 16×16 区块或 8×8 区块的「region」）同一阶段只有一个写者；跨区域交互走只读快照或延迟命令（命令在阶段末按固定顺序应用）。
- tick 时长目标：20 TPS = 50 ms 预算；服务端记录每阶段/每插件耗时。

### 4.4 事件总线：冷/热分离

- **冷事件**（低频，可字符串/类型化、可取消）：登录、方块破坏、玩家命令、物品使用、实体死亡、自定义事件。带优先级与 `pre/post` 阶段。
- **热事件**（高频）：实体 tick、方块 tick、伤害结算、邻居更新。**不提供逐实例事件总线**；改为：
  - 编译/解析期订阅表：插件启用时声明感兴趣的实体/方块/物品 RawId 集合与回调；内核在冻结时把回调拍平进 dispatch 表。
  - 批量形态：`fn on_entity_tick_batch(&self, ctx, &mut [EntityState])`，一次处理一片。
  - 伤害等管线化：`DamagePipeline` 阶段列表（免疫 → 护甲 → 附魔 → 药水 → 插件修正 → 应用），每阶段是扁平函数指针列表，无分配。

### 4.5 配置、文档与权限

- 插件配置复用 `qexed_config`/`qexed_toml`（注释保留、热重载），schema 由 `qexed_doc` 生成。
- 能力清单（`[capabilities]`）在加载期校验；T2/T3/T4 强制执行（WASM 由宿主 WIT 接口天然限制；JVM 用独立 ClassLoader + 仅暴露桥接 API，可选进程隔离）。

### 4.6 热重载与代际切换

- 配置/注册表/行为表用 `ArcSwap<Snapshot>` 持有；重载流程：构建新快照 → 在 tick 边界（阶段间）切换 → 旧快照引用计数归零后释放；状态迁移通过显式 `migrate(old, new)`。
- 注册表只允许「追加条目」热重载；删除/重编号需重启或断开客户端重同步。
- 原生动态库热重载不 `dlclose`（避免 UB/泄漏），采用代际泄漏或「重启进程」策略；WASM 可完整重建实例。

---

## 5. 场景 1：同屏 1 万只僵尸（亿万僵尸）

### 5.1 数据布局

- 实体 ID：`EntityId { index: u32, generation: u16 }`（slot map / 世代索引），`HashMap` 仅用于外部句柄映射（玩家/插件句柄），模拟内部用稠密数组。
- 组件按 SoA 存于区域/世界（或 ECS archetype 列）：
  - `ZombieState` 约 80–128 B：位置(12B f32×3)、速度(12B)、偏航/俯仰(8B)、AI 状态(4B)、目标实体(8B)、冷却/计时(8B)、血量(4B)、属性引用(4B)、RNG 状态(8B)、标志位(4B)。
  - 1 万只 ≈ 1 MB，常驻 L2/L3，顺序遍历即可。
- 空间索引：按区块/子区块（如 8×8×8 或 16×16 列）的均匀网格 + 每格实体链表/紧凑数组；感知/索敌/近战/避让查询 O(邻居格数量)。增量更新（移动跨格才迁移）。

### 5.2 AI 与寻路

- 默认 AI：数据驱动「目标（goal）+ 感知器 + 动作」编译为状态机；每实体独立 RNG（种子由实体 UUID/ID + 世界种子派生，xoshiro/legacy 与 `qexed_world` 的 RNG 对齐）。
- **流场寻路**：1 万只不可能每只 A*。按目标（玩家/据点）计算 16×16 区块或更粗的代价流场（多源 BFS/Dijkstra），同一目标的所有僵尸共享；流场按需/摊销更新（如目标移动超过阈值或每 N tick）；宏观层用区域门户图，局部用转向 + 局部避让（空间网格采样）。
- 插件可注册自定义 `PathPlanner` 服务（T1/T2/T0），内核默认流场作为 fallback。

### 5.3 并行与确定性

- 系统切分：感知（空间查询）→ 决策（状态机）→ 转向/避让 → 移动/碰撞 → 伤害结算 → 同步。
- 任务单元 = 区域（例如 8×8 区块）；每区域独立实体集合，区域间只读邻居快照；跨区域效果（攻击命中、生成）写入延迟命令队列，阶段末按 `(tick, region, seq)` 排序应用 → **确定性**（同种子同输入同结果）。
- 线程池：固定大小 rayon/自建 worker；tick 线程只做阶段栅栏与合并，不做重计算；IO（tokio）线程不参与模拟。

### 5.4 LOD 与错峰

- 按距离玩家的模拟等级：近（≤32 格）每 tick 全量；中（≤64）每 2–4 tick；远（≤128）每 8–20 tick 或仅做简化移动；更远休眠（仅保留数据，不 tick）。
- 错峰：实体按 `(id % stride)` 分桶，避免同 tick 尖峰；动画/位置同步也按等级降频。
- 生成/销毁：批量命令，区域加载时一次性生成。

### 5.5 网络同步（1 万实体的真正瓶颈之一）

- 每玩家追踪范围（如 48–64 格）+ 视锥可选；每 tick 只同步可见集合。
- 包合并与复用：每连接一个出站缓冲，同 tick 的生成/移动/元数据包批量写入，统一压缩；避免每包一次分配/锁；`PacketSink` 增加批量写接口。
- 增量：位置/朝向按阈值（`delta > ε`）与降频发送；元数据仅变化时发；远距实体不发送移动包。
- 预算参考：1 万可见实体 × 20 TPS 的包量与压缩后带宽需实测（目标：单连接出站编码 ≤ 2–3 ms/tick；CPU 主要花在压缩，可把压缩放到 IO 线程池并行）。

### 5.6 插件 AI 接口（批量、零跨界）

```rust
/// 由插件注册，按实体类型 RawId 解析成扁平表；每区域每 tick 调用一次。
pub trait EntityBehavior: Send + Sync {
    fn on_spawn(&self, ctx: &mut SpawnCtx, e: &mut EntityState) { let _ = (ctx, e); }

    /// 批量 tick：输入/输出都在切片上；禁止逐实体回调插件。
    fn tick_batch(&self, ctx: &mut BehaviorCtx, entities: &mut [EntityState]);

    fn on_damage(&self, ctx: &mut DamageCtx, e: &mut EntityState, dmg: &mut Damage) { let _ = (ctx, e, dmg); }
}
```

- T1 原生：直接传 `&mut [EntityState]`（布局用 `#[repr(C)]` + 版本号校验）。
- T2 WASM：guest 预分配线性内存缓冲区，宿主 `memcpy` 整批输入/输出（1 万 × 96 B ≈ 1 MB，约 0.1 ms 量级），一次调用 `tick_batch(ptr, len, tick)`；组件模型路径用 `list<entity>` 仅用于冷接口。
- T3 JVM：热路径用直接 `ByteBuffer` 共享批数组 + 每 tick 一次 JNI 调用；不提供逐实体 tick 回调（默认禁用，需显式开启并计入看门狗）。

### 5.7 验收基准（草案）

- 硬件基准机（如 8 核桌面 CPU）上，10,000 只僵尸、50 名玩家（或模拟追踪）、脚本化 AI：
  - 模拟阶段（感知+决策+转向+移动+伤害）≤ 10 ms/tick（P99），整 tick ≤ 50 ms。
  - 内存：实体状态 ≤ 2 MB；每 tick 临时分配趋近 0（用计数分配器断言）。
  - 网络：出站编码 ≤ 3 ms/tick/连接（模拟 64 格内可见）。
- 压测工具：`qexed-bench zombies --count 10000 --ticks 600 --seed 12345`，输出每阶段耗时与分配统计；CI 设回归阈值（如 +15% 报警）。

---

## 6. 场景 2：Bukkit API 转译层

### 6.1 目标与边界

- 让常见 Bukkit/Spigot 插件（`plugin.yml` + jar）在 qexed 上加载运行，API 通过桥接层翻译到内核服务。
- **不支持** CraftBukkit/NMS 内部类（`net.minecraft.*` / `org.bukkit.craftbukkit.*`）；明确文档化。Paper API 子集按需扩展。

### 6.2 架构

```
qexed_kernel ──(JNI)── qexed_bukkit_bridge.jar (Java)
   │                     ├─ org.bukkit.* 实现（Server/World/Player/Entity/Block/ItemStack/Event/Scheduler/...）
   │                     └─ PluginClassLoader（每插件一个 URLClassLoader，父加载器 = bridge）
   └─ 服务：WorldAccess / EntityAccess / RegistryAccess / Scheduler / EventBus / Commands / Permissions
```

- 嵌入方式：`jni` crate 创建 JVM（OpenJDK 21/25，`-Xmx` 可配），Java 侧常驻桥线程 + 回调注册表；内核在 tick 边界把待处理调用批量投递到 JVM，JVM 结果在阶段末回传。
- **隔离备选**：独立 JVM 子进程 + 共享内存（mmap）+ 控制通道（管道/socket）。优点：JVM 崩溃/卡死不拖垮服务端，可热重启；代价：跨进程 µs 级延迟与显式共享布局。建议抽象出 `BridgeTransport`，先做进程内 JNI，保留切换子进程的能力。
- 线程模型：Bukkit 的「主线程」语义映射为内核的 `BukkitSync` 阶段（单线程串行执行同步任务）；区域并行 tick 期间禁止 Java 回调直接访问世界（通过快照/批量视图）；异步任务走内核异步执行器。文档明确与 Paper/Folia 的线程语义差异。

### 6.3 关键转译点

1. **插件加载**：解析 `plugin.yml`（`name/main/depend/softdepend/loadbefore/api-version/commands/permissions`），映射为内核插件清单与依赖拓扑；每插件独立 ClassLoader（支持 `/reload` 式卸载需丢弃 ClassLoader 并清理静态引用，尽力而为）。
2. **类型映射**：`Material`/`NamespacedKey` ↔ 内核 `ResourceKey`；旧版数字 ID/材料名 → 现代命名空间映射表（随注册表生成）；`Location`/`Block`/`Entity`/`ItemStack` 是薄句柄（缓存 ID，延迟取数据，避免跨 JNI 拷贝）。
3. **事件**：Java 监听器注册时反射读取 `@EventHandler` 得到事件类集合 → 桥接层把「兴趣集合」上报内核 → 内核只为被订阅的事件类型生成/转发（**未订阅的事件零开销**）；热事件（伤害/方块物理/实体移动）在 Java 侧合并或降频，禁止在 10k 规模下逐实体派发；可取消事件返回 `cancel` 标志；自定义事件双向桥接。
4. **调度器**：`BukkitScheduler` 同步/异步/延迟/重复任务映射到内核 tick 调度器（时间轮）与异步线程池；`runTask` 进入 `BukkitSync` 阶段；`runTaskTimer` 按 tick 计。
5. **世界/方块/实体 API**：批量读取接口（如 `getBlocks(region) -> byte[]`/直接缓冲）优先；单点 API 走缓存句柄 + 原生 ID 查表；区块数据用直接 `ByteBuffer` 零拷贝。
6. **命令/权限/配置**：映射到内核命令服务/权限服务；`FileConfiguration`（YAML）由 Java 侧实现，读写走插件数据目录。
7. **注册表联动**：Bukkit 自定义物品/方块（通过桥接 API 或数据包）落到内核注册表，同步给客户端（见场景 3）。

### 6.4 性能护栏

- **每插件 tick 耗时统计 + 看门狗**：超预算（如 10 ms）记录/告警，可选自动禁用；`tick_budget_ms` 清单声明。
- JNI 跨界成本控制：批量/直接缓冲；缓存 `jmethodID`/`jfieldID`；对象池；避免每调用创建 `jstring`/数组。
- 明确性能分级：事件订阅过滤（只转发被监听类型）、热事件默认合并/降频、逐实体 tick 回调默认关闭。
- 压测用例：1 个「每 tick 遍历附近实体」的典型 Bukkit 插件在 1 万实体下的退化曲线；与纯 Rust/WASM 插件对比，作为文档数据。

### 6.5 验证

- 真实插件集成测试：最小 `plugin.yml` 插件（监听事件、调度任务、改方块、发消息、注册命令/权限、读写配置）；用公开的轻量插件样本（或自写等价插件）做回归；黄金行为断言。

---

## 7. 场景 3：自定义注册表

### 7.1 模型

```rust
pub struct ResourceKey { pub namespace: Arc<str>, pub path: Arc<str> } // "acme:my_block"
pub struct RawId(u32); // 稠密索引，注册表内唯一

pub struct Registry<T> {
    entries: Box<[T]>,          // 按 RawId 索引，热路径直接切片
    by_key: HashMap<ResourceKey, RawId, FxBuildHasher>, // 仅冷路径（命令/配置/网络/存档）
    frozen: bool,
}
```

- 注册表种类：方块、方块状态、物品、实体类型、方块实体类型、群系、维度、属性、粒子、声音事件、配方、附魔、药水效果、村民职业、伤害类型等。
- **稳定编号**：原版条目先按协议/数据包固定顺序分配；插件条目在启用期按 `(namespace, path)` 排序追加；**只追加不重排**；热重载新增条目追加到末尾，删除需重启或重连重同步。
- 快照：`ArcSwap<RegistrySnapshot>`；tick 内读取无锁；重载在 tick 边界切换。
- 世界持久化：区块/物品/实体 NBT 中存**命名空间字符串键**（或调色板表 + 字符串），不直接依赖 RawId，保证插件增删不损坏存档。

### 7.2 自定义方块/物品的协议同步

- **1.20.5+（协议 766+）**：Configuration 阶段 `registry_data` 包携带完整注册表（含插件自定义条目 NBT/网络编码）；物品/方块状态 ID 随注册表顺序确定；需要为每个协议代际生成编码器（复用 `qexed_packet_id_table` 与 `qexed_translate` 版本知识）。
- **1.13–1.20.4**：无通用注册表同步；自定义方块需借原版方块状态映射（如 note_block 状态 / 展示实体 / 资源包）或客户端 mod；自定义物品用 `custom_model_data` + 资源包；在文档中明确各协议代际能力矩阵。
- **1.7–1.12**：数字 ID/元数据受限；通过 `qexed_translate` 做降级映射或拒绝同步（仅服务端逻辑可用）。
- 客户端资源包：自定义方块模型/贴图/语言由插件提供资源包，服务端合并并通过 `resource_pack` 下发（支持多插件资源包合并与 SHA-1 校验）。

### 7.3 注册 API 与校验

- 声明式（数据包 JSON/TOML，如 `data/<ns>/qexed/block/*.toml`）+ 代码 API（T0/T1/T2 通过 WIT/服务调用）。
- 校验：重复键、缺少依赖条目（如方块缺物品、物品缺模型）、标签引用、父类型存在、数值范围；失败则回滚该插件的全部注册项。
- 依赖顺序：插件 A 注册的方块可被插件 B 的配方/群系引用（B 声明依赖 A）；跨插件引用按拓扑解析。
- 标签/扩展：其他插件可向已有标签追加条目（追加式，冲突检测）。

### 7.4 性能

- 热路径：`registry.block_by_state(state_id)` → `entries[raw_id]` 数组索引；方块状态用紧凑表（u32 state id → 属性位打包 + 默认方块行为 RawId），无哈希。
- 行为表按 RawId 索引（`Box<[BlockBehaviorFn]>`），解析期填充（见场景 5）。
- 注册表冻结后只读；重载用 ArcSwap 换表，旧表引用归零释放。

---

## 8. 场景 4：批量计算（熔炉/漏斗/作物等）

### 8.1 问题

逐方块实体 `HashMap<Pos, Box<dyn BlockEntity>>` + 每 tick 虚调用 + 全局扫描，在 10 万–100 万规模下不可行。

### 8.2 设计

- **存储**：方块实体按类型分桶，区块本地 SoA 数组（如 `FurnaceState { pos, cook, fuel, burn, input: ItemSlot, fuel_slot, output, dirty: bool }`），全局 `BlockEntityId` 索引；非活跃（未燃烧/无变化）不进入 tick 循环。
- **活跃集与脏位图**：`active: BitSet`（每类型/每区块）；只有活跃项被遍历；进入/离开活跃在状态转换时更新；发送同步只发 `dirty` 项（`block_entity_data` 批量写）。
- **计划刻（Scheduled Ticks）**：时间轮/环形桶（`Vec<Vec<ScheduledTick>>` 按 tick 模 N），避免每 tick 全量扫描；支持「在某个未来 tick 唤醒」的惰性计算（如燃料耗尽时排一个 wake-up，而不是每 tick 轮询）。
- **批处理系统**：`FurnaceSystem` 是注册到 `BlockTicks` 阶段的系统：按区域切分，`for_each_region_parallel(|region| process_furnaces(region.furnaces_slice, &recipes, &mut cmds))`；纯函数式（无锁），输出写入延迟命令缓冲（产物入箱/弹出、方块状态变化、音效/粒子），阶段末按确定顺序应用。
- **漏斗/网络**：不做每 tick 逐漏斗轮询；把漏斗网络建成图，变更/定时唤醒时做队列传播（BFS/事件驱动），每 tick 限制处理预算（如每网络最多 N 次转移）。
- **插件覆盖**：插件可为某方块实体类型注册 `BatchProcessor`（替换/包裹默认），接口是整批切片：

```rust
pub trait BlockEntityBatch: Send + Sync {
    fn tick_batch(&self, ctx: &mut BlockEntityCtx, states: &mut [FurnaceState]);
}
```

- 并行：不同区域可并行；同一容器/网络内部保持顺序（按坐标排序）；跨区域转移用命令缓冲。

### 8.3 验收基准（草案）

- 100,000 个活跃熔炉（每 tick 都在烧）≤ 1 ms/tick（8 核）；1,000,000 个空闲熔炉 ≈ 0（不遍历）。
- 10,000 个漏斗网络每 tick 传播 ≤ 1 ms。
- 分配统计：稳态每 tick 临时分配趋近 0。

---

## 9. 场景 5：实体/方块/物品 AI 覆盖

### 9.1 行为槽与覆盖语义

- 每种实体/方块/物品类型有一组**行为槽**（slot）：`spawn`、`tick`（批量）、`damage`、`interact`、`use_item`、`block_place`、`block_break`、`block_tick`、`neighbor_update`、`target_select` 等。
- 插件注册声明：`(target RawId 或标签, slot, op, priority)`：
  - `replace`：替换槽实现（精确键）；
  - `wrap`：包裹前一个实现（链式，前→后）；
  - `add`：追加并行/附加目标（如 AI goal 列表加一项）；
  - `disable`：禁用某槽（显式）。
- **解析期拍平**：插件启用/重载时按 `priority`（内核 < 原版 < 插件按加载序/显式优先级）解析成最终表：`Box<[SlotImpl]>`，按 `RawId` 直接索引；tick 中零字符串查找、零 `HashMap`、零动态注册。
- 冲突诊断：同优先级同键冲突报错/警告并给出解析结果；`wrap` 链深度限制。

### 9.2 数据驱动 + 代码动作

- 数据驱动：行为树/目标表（JSON/TOML）描述「条件（感知器）→ 动作（移动/攻击/播放动画/放方块）」；内核解释执行（编译为扁平状态机字节码，避免逐节点虚调用）；适合大多数 AI 覆盖。
- 代码动作/感知器：T1/T2 插件注册自定义动作（函数指针/批量调用）；与数据驱动混用：数据定义流程，代码提供原子动作。
- 自定义实体类型（场景 3 注册）必须注册行为槽，否则用类型默认/占位行为。

### 9.3 伤害与交互管线

- 伤害：固定阶段列表（免疫/无敌帧 → 难度/游戏模式 → 护甲 → 附魔/抗性 → 药水/状态 → 插件修正 → 应用与死亡），每阶段扁平列表，仅当有订阅者时执行；`Damage` 结构栈上/池化，无分配。
- 方块交互/物品使用：`ItemUse` 行为表按物品 RawId 索引；未注册走默认（原版）行为；冷路径，可单次调用（不要求批量）。
- 热重载：行为表随注册表快照在 tick 边界切换；旧表释放。

### 9.4 沙箱与预算

- T2 WASM 行为调用受 fuel/epoch 限制（每 tick 预算），超时中断并记录，降级为默认行为；不阻塞 tick。
- 每插件每 tick 耗时统计（看门狗），超 `tick_budget_ms` 告警/禁用。

---

## 10. 横切设计

### 10.1 线程模型

```
tokio runtime (IO)                       simulation pool (fixed, e.g. N-2 cores)
  per-connection read task ──(inbound)──▶ tick 线程/阶段栅栏 ──▶ region jobs (rayon/crossbeam)
  per-connection write task ◀─(outbound)── Sync 阶段批量编码/压缩
```

- 入站：IO 任务只做帧读取/解密/解压/基础包 ID 识别，把解码后的命令放入每 tick 队列；tick 开始时统一应用（登录/状态等非 tick 阶段可按需即时处理）。
- 出站：模拟阶段产生「每连接出站缓冲」（或按区域的增量），Sync 阶段批量编码/压缩，IO 任务发送；压缩可在 IO 线程池并行。
- 无锁热路径：区域单写者、ArcSwap 快照、原子队列；锁只出现在冷边界（连接注册、插件重载、日志）。

### 10.2 内存与分配纪律

- tick 内使用 bump/arena 分配器（每 tick 重置）或对象池；热路径避免 `Vec`/`String`/`HashMap` 新分配；`SmallVec`、`rustc-hash`、`IndexMap`/稠密数组。
- 实体/方块实体/物品用句柄与槽位数组；网络包复用缓冲。
- 断言工具：测试/基准里挂计数分配器，稳态 tick 分配数 = 0（或极小阈值）。

### 10.3 确定性与可复现

- 实体 RNG 独立且可播种；并行结果与区域划分无关（跨区域效果延迟命令 + 固定排序）；避免 `HashMap` 迭代顺序影响模拟（用有序/索引容器）；重放/回放测试可用于回归。

### 10.4 可观测性与性能门槛

- `tracing` span：每阶段、每系统、每插件耗时；`/qexed profile` 命令导出最近 tick 统计。
- 基准套件（criterion 或自带 bench 二进制）：10k 僵尸、100k 熔炉、10k 注册表条目查表、WASM/原生/JNI 批量调用开销、插件事件派发；CI 阈值回归报警。
- 看门狗：每插件 tick 预算与总耗时统计；超时记录（可选自动禁用）。

### 10.5 安全

- T2 WASM：线性内存隔离 + 能力清单（WIT 接口仅暴露允许的服务）+ fuel/epoch 超时。
- T1 原生：受信任，文档明确同进程风险；可选签名校验与来源白名单。
- T3 JVM：进程内 JNI 共享风险；可选子进程隔离；Java 插件仅能访问桥接 API（自定义 ClassLoader + 不暴露内核类）。
- 插件数据目录隔离（`plugins/<id>/`），配置校验。

---

## 11. 分期路线图（结合当前仓库）

### Stage 0：内核契约与内置插件化（T0）

- 新 crate：`qexed_kernel`（插件宿主/生命周期/服务注册表/配置/能力清单）、`qexed_schedule`（tick 阶段 + 并行调度 + 时间轮）、`qexed_registry`（注册表 + 原版数据）、`qexed_ecs`（实体/组件/空间网格，或先最小自研）。
- 把 `qexed_status` / `qexed_login` / `qexed_configuration` / `qexed_door` 的流程编排、`qexed_translate` 的转译链、`qexed_world` 包装为 T0 插件/服务，保持现有 54 协议测试全绿。
- 基准骨架（分配计数、阶段计时、空插件开销测试）。
- 验收：现有 `cargo test --workspace` 与 54 协议矩阵不回退；插件空 tick 开销 < 1 µs；注册表查表 < 5 ns。

### Stage 1：Play 核心与规模压测

- 区块流送（`qexed_world` 生成 → 网络区块包）、玩家/实体同步基础、10k 僵尸压测（脚本 AI）、100k 熔炉批处理、行为槽/扁平表、批量网络出站。
- 验收：10k 僵尸 20 TPS（模拟 ≤ 10 ms/tick）；100k 活跃熔炉 ≤ 1 ms/tick；内存/分配达标。

### Stage 2：动态插件（T1/T2）

- 原生 SDK（`abi_stable` 或 C ABI + 版本校验）；WASM 运行时（wasmtime + 批量 ABI + 组件模型冷接口）；`qexed-plugin` CLI 模板；沙箱能力/预算。
- 验收：同一 10k 僵尸/100k 熔炉基准下，WASM 批量 AI 额外开销 ≤ 10–15%（相对 T0），原生 ≤ 2%；超预算插件被中断不拖垮 tick。

### Stage 3：Bukkit 桥（T3）

- JNI 桥 + Java bridge jar（loader/events/scheduler/world/entity/block/item/inventory/commands/permissions/config）；事件兴趣过滤；每插件计时；集成测试插件集。
- 验收：测试插件集全部通过；热事件未订阅时零转发；1 万实体场景下桥接层开销有基线数据与文档限制。

### Stage 4：自定义注册表网络同步与生态

- 自定义方块/物品/实体注册 + 协议代际网络编码（779 起，逐步覆盖 54 协议降级矩阵）；资源包合并；插件市场式清单/校验。
- 验收：自定义方块/物品在 779 客户端可见可用；旧协议按矩阵降级不崩溃；存档跨插件增删可读。

---

## 12. 依赖选型（待 `cargo add` 实测版本）

- 已有可复用：`rustc-hash`、`smallvec`、`indexmap`、`hashbrown`、`tracing`、`serde`、`bytes`、`tokio`、`flate2`。
- 需新增（按需引入，避免一次性堆叠）：
  - 并行：`rayon`（或自建 crossbeam worker）。
  - 快照：`arc-swap`。
  - ECS：优先自研最小 SoA/archetype（可控、编译快）；若选 `hecs`/`bevy_ecs` 需评估编译时间与调度语义（bevy_ecs 自带并行调度/变更检测，但依赖重）。
  - WASM：`wasmtime`（+ `wit-bindgen` 组件模型）；AOT 预编译缓存（Cranelift cache）。
  - 原生 ABI：`abi_stable`（或 `stabby`；C ABI + `cbindgen` 最稳但手写多）。
  - JVM：`jni` crate + 运行时 OpenJDK（可选子进程 IPC：共享内存 `memmap2`）。
  - 脚本：`mlua`（Lua/Luau）或 `rhai`。
  - 基准/剖析：`criterion`（dev-dep）、`tracing-subscriber`。

---

## 13. 风险与对策

| 风险 | 影响 | 对策 |
|---|---|---|
| 「万物插件」过度抽象导致热路径虚调用/查表 | 10k 实体掉 TPS | 内核只提供粗粒度/批量契约；行为表按 RawId 拍平；性能预算进 CI |
| WASM 逐调用开销高 | 批量 AI 慢 | 批量 ABI + 线性内存零拷贝；热路径首选 T1/T0；组件模型仅冷接口 |
| Bukkit API 面巨大且线程语义不同 | 兼容成本高、行为不一致 | 明确支持子集与线程模型文档；事件兴趣过滤；热事件降频；进程隔离备选 |
| JNI 嵌入 JVM 崩溃/卡死 | 整服不可用 | 抽象 `BridgeTransport`，可切子进程隔离；看门狗 |
| 自定义方块旧协议不可见 | 玩家看不到 | 按协议代际能力矩阵降级（资源包/展示实体/拒绝）并文档化 |
| 原生插件 ABI 随 Rust 版本漂移 | 崩溃/UB | 版本化 C ABI/abi_stable 校验；工具链 pin；不热卸载 |
| 并行 tick 破坏确定性/引入竞态 | 难复现 bug | 区域单写者 + 延迟命令固定排序 + 独立 RNG + 回放测试 |
| 注册表热重载重编号 | 存档/客户端错乱 | 只追加编号；持久化用命名空间键；删除需重启/重同步 |
| 压缩/发包成为 10k 实体瓶颈 | 带宽/CPU 爆 | 追踪范围 + 降频 + 批量缓冲 + IO 线程并行压缩 + 增量 |

---

## 14. 待决策问题

1. 目标硬件与最低 TPS/SLA（决定 10k 僵尸预算按几核、多少玩家可见计算）。
2. 是否允许受信任的原生动态库（T1）插件，还是只允许 T0/T2/T3？
3. Bukkit 兼容目标是「常见插件可用子集」还是「尽量不改 Spigot jar 全量运行」？是否接受 JVM 进程内嵌入（或要求子进程隔离）？
4. 是否需要热重载（配置/注册表/行为表/WASM 实例）；原生插件是否可接受「重载需重启」？
5. 自定义方块/物品是否必须对原版客户端可见（决定资源包与协议降级投入）；最低支持哪些协议？
6. 是否需要确定性模拟（回放/反作弊/多服一致）？
7. 「万物皆插件」的范围是否包含协议转译步骤/网络包处理（建议包含，但以 T0 静态插件形式保证性能）。

---

## 15. 附录：WASM 异步、批量与订阅 API 设计（区块 / 变化订阅 / 红石）

### 15.1 异步模型：两条路线，默认宿主驱动

**模型 A（默认推荐）：宿主驱动的事件/拉取模型**
- WASM guest 只导出同步、短小、无阻塞的函数（`on_enable`、`on_tick`、`on_chunk_changes`、`on_async_results`…），没有 `await`。
- 异步工作（区块加载/生成、磁盘、网络、HTTP/DB）由宿主在 tokio / worker 线程池执行；结果在 **tick 边界**批量投递回 guest。
- guest 用「请求 token + 完成事件」表达异步流程：发起请求立即返回 `token`，后续 tick 收到 `AsyncResult { token, status, payload }`，guest 自己维护状态机。
- 优点：不阻塞 tick、投递顺序可控（确定性）、API 简单、调用快；缺点：多步异步流程要写成状态机。

**模型 B（冷路径可选）：wasmtime async 挂起 guest 栈**
- 用 wasmtime 的 async 支持（`Config::async_support(true)`、`Func::call_async`、`func_wrap_async`）：guest 调用的宿主函数可以是 async，宿主 await 时 wasmtime 挂起 guest 执行栈，guest 看起来像「同步阻塞调用」。
- 只允许运行在**插件专属 worker actor** 上（每个实例一个串行消息循环），绝不能跑在 tick 线程；结果与命令在 tick 边界由内核应用。
- 适合：插件命令/后台任务里的多步异步（读配置 → 拉 HTTP → 写数据库）；热路径仍用模型 A 的批量函数。
- 注意：组件模型异步接口仍在演进，需按实际 wasmtime 版本验证；不依赖 guest 侧自带 async 运行时或实验性 stack switching。

**两条铁律**
1. tick 线程永不 `await`、永不阻塞、永不等待 WASM 异步结果。
2. 一个 WASM 实例同一时刻只有一个执行上下文（单写者）：tick 调用与异步结果投递都经实例消息队列串行化。

### 15.2 调用约定与线性内存批量 ABI

- 所有宿主 import 都是同步、非阻塞、O(1) 的：写入命令队列、返回 token、读写 guest 线性内存；**禁止**在 import 里做磁盘/网络/等待。
- 批量数据用**版本化二进制布局**（小端、固定字段、带 header `{abi_version, kind, count, stride}`），guest 侧用 `bytemuck`/手写解码直接切片读取。
- 数据传递：guest 导出 `alloc(len) -> ptr`（或预分配固定缓冲 + `reserve(len)`），宿主 `Memory::data_mut()` 直接 `memcpy` 写入后调用 guest 回调；反向同理。1 MB 拷贝 ≈ 0.05–0.1 ms 量级，远低于逐元素跨界。
- 不提供「逐方块/逐事件」的跨界 API（`get_block(x,y,z)` 只作为冷路径便利函数，热路径禁用）。
- 每插件限制：单次 payload 上限（如 16 MB）、每 tick 调用次数/总字节上限、未完成请求上限（如 64）、墙钟超时（epoch/fuel + 看门狗）。
- 命令缓冲：guest 返回 `CommandBatch`（`SetBlock`/`SetBlockBatch`/`SetBlockEntityData`/`SetPower`/`ScheduleBlockTick`/`SpawnEntity`/`PlaySound`…），内核在阶段末校验（权限/边界/区域所有权）并按 `(tick, region, seq)` 排序应用；命令携带 `origin_plugin`，用于订阅防反馈环。

### 15.3 获取区块（批量）

```text
request_chunk_batch(region: ChunkRect, layers: Layers, filter: BlockFilter) -> token
```

- `region`：区块矩形（建议上限如 32×32，超大用游标分批）；`layers`：`states | block_entities | light | heightmap | biomes`；`filter`：`Any | Ids(&[u32]) | Tags(&[&str]) | NonAir` 等，宿主只提取插件需要的层与方块，减少体积。
- 宿主侧在 worker 线程并行加载/生成/提取；完成时在 tick 边界投递：

```text
on_async_results(ptr: i32, len: i32)   // AsyncResult[]，按 token 排序
  AsyncResult { token, status(Ok/Err/Cancelled), kind: ChunkBatch, ptr, len }
```

- `ChunkBatch` 布局：每个区块含 `min_y/height`、按 section 的调色板（`palette: u32[]` + 位打包索引 `data: u64[]` + `bits_per_entry`），或按 `filter` 扁平输出 `(local_pos, state)`；附 `version/tick` 快照标记，过期可重取。
- 同步读取：在 tick 回调中可 `chunk_batch_read(handle, dst_ptr, cap) -> len` 读已完成结果；大区域用游标 `next_chunk_slice(handle, max_chunks)` 分批取。
- 多插件请求同一区块时宿主合并加载（coalesce），按订阅/请求者分发。

### 15.4 订阅区块/方块变化

```text
subscribe_chunk_changes(region: ChunkRect, filter: ChangeFilter, opts) -> sub_id
unsubscribe(sub_id)
```

- `ChangeFilter`：方块 RawId 集合/标签（如 `#minecraft:redstone_components`）、变化种类（`block_state | block_entity | light | biome | section_load | section_unload`）、`exclude_origin`（不接收自己命令引起的变化）。
- 内核维护「订阅表 + 区块位图」；区块写入热路径先做 O(1) 位图判定，**没有订阅者则零额外开销**。
- 投递：每 tick 在 `PostTick` 阶段收集脏记录 → 按位置合并（默认保留最终态，可选 `old→new` 链）→ 按 `(tick, chunk, pos)` 排序 → 过滤 → 打包 → 一次调用：

```text
on_chunk_changes(sub_id: u32, ptr: i32, len: i32)
  ChangeRecord { chunk_x, chunk_z, local_pos, old_state, new_state, kind, cause, origin_plugin, tick }
```

- 无变化不调用；同一 tick 同一位置多次变化默认合并为一条，降低红石/流体刷屏。
- 背压：guest 处理慢时只保留每个位置的最新态（可配置丢中间态）、队列上限、超限告警/限流；订阅在插件禁用/卸载时自动取消。
- 区块加载/卸载事件单独批量回调 `on_chunk_lifecycle(ptr, len)`，便于插件维护按区块的状态缓存。

### 15.5 红石

- 红石引擎是内核 T0 系统（原版语义：邻居更新扇出、信号传播、计划刻、准连接性、充能/弱充能等）；**不逐邻居回调 WASM**。
- 读：
  - `subscribe_redstone(region, filter) -> sub_id`，每 tick 合并净变化后批量投递 `SignalChange { pos, block, old_power, new_power, cause }`；
  - `read_power(region) -> PowerBatch`（`u8` 数组，按区域批量）。
- 写：命令 `SetPower`、`ScheduleBlockTick`、`NotifyNeighbors`；阶段末统一应用，避免插件在回调中直接改世界。
- 自定义红石元件：注册方块行为槽（按 RawId 拍平），批量接口：
  - `signal_query_batch(&[SignalQuery]) -> &[SignalOutput]`（弱充能/强充能查询）
  - `neighbor_update_batch(&mut [NeighborUpdate])`（整区域一批）
  - `signal_emit_batch(&mut [SignalEmit])`
  - `tick_batch(&mut [BlockState])`（计划刻）
  每批受 fuel/epoch 与插件 tick 预算约束。
- 级联：同一 tick 内的红石级联由内核引擎完成，插件默认看到合并后的净变化；需要中间态可开 `raw_updates`（有序、带 cause 链、限额）。
- 性能量级：1 万个红石元件变化 ≈ 每条记录 16–24 B，合计几百 KB；宿主并行收集，guest 一次回调处理。

### 15.6 并发与实例池

- 单实例 = 单线程串行执行；热批量（区域并行）需要**实例池**：按 region worker 分片实例化同一组件（`InstancePre` + pooling allocator），插件热状态放内核组件列或宿主共享存储，guest 静态变量只放只读缓存。
- 池大小可配（如 = min(区域 worker 数, 4)）；跨实例协作只能通过内核服务（命令、共享存储、订阅）。
- 异步结果投递顺序确定性：按 `(tick, token)` 排序；需要真实并发的插件显式声明非确定性。
- 实例崩溃/陷阱：该实例销毁重建，插件状态从内核快照恢复或禁用插件；不影响 tick。

### 15.7 伪代码（Rust WASM guest，模型 A）

```rust
#[no_mangle] pub extern "C" fn on_enable() {
    // 订阅出生点周围 16×16 区块的方块变化，只关心红石元件与自身方块
    let filter = ChangeFilter::tags(&["minecraft:redstone_components"])
        .exclude_origin(true);
    subscribe_chunk_changes(ChunkRect::around(0, 0, 16), filter, Default::default());
    // 异步请求区块（宿主生成/加载，完成后事件投递）
    let token = request_chunk_batch(
        ChunkRect::around(0, 0, 4),
        Layers::STATES | Layers::BLOCK_ENTITIES,
        BlockFilter::NonAir,
    );
    STATE.pending.insert(token);
}

#[no_mangle] pub extern "C" fn on_async_results(ptr: *const u8, len: usize) {
    for r in decode_async_results(ptr, len) {
        if let Some(batch) = r.chunk_batch() {
            for chunk in batch.chunks() {
                // 调色板/位打包直接在 guest 内解码，无逐方块跨界调用
                for (pos, state) in chunk.non_air_blocks() {
                    if is_redstone_lamp(state) { STATE.lamps.insert(pos); }
                }
            }
        }
    }
}

#[no_mangle] pub extern "C" fn on_chunk_changes(sub: u32, ptr: *const u8, len: usize) {
    let mut cmds = CommandBatch::new();
    for c in decode_changes(ptr, len) {
        if STATE.lamps.contains(&c.pos) && c.new_power() != c.old_power() {
            cmds.set_block(c.pos, lit_state(c.new_power()));
        }
    }
    submit_commands(&cmds); // 内核在阶段末应用
}

#[no_mangle] pub extern "C" fn on_tick(tick: u64) {
    // 处理订阅/异步完成之外的轻量逻辑；重活留给批量回调或异步请求
}
```

WIT/组件模型接口（冷路径，可读性好、类型安全）可包装同一语义；热路径仍走上述核心模块批量 ABI，避免组件模型逐字段编解码开销。

### 15.8 与 T1/T3 的对照

- **T1 原生插件**：Rust async 自然可用；tick 批量回调直接拿 `&mut [T]` 零拷贝；区块/变化/红石走同一套订阅与批量语义（宿主回调直接传切片视图），可真正多线程并行（每区域一个实例或同一插件的 `Sync` 行为）。
- **T3 JVM 插件**：不提供逐方块/逐红石回调；用直接 `ByteBuffer` 批量视图 + 每 tick 一次 JNI 调用；事件兴趣过滤 + 合并；热事件默认关闭。
- **T0 内置插件**：直接用内核内部类型与引用，无拷贝；仍遵守阶段/命令/订阅规则，保证可替换性与确定性。

---

## 16. 附录：性能优化类插件（以红石引擎为例）

### 16.1 需求变化：优化插件不是「旁观者」

如果红石引擎写死在 T0 内核里，插件最多只能订阅/统计，无法真正优化（去重、合并、换算法、改调度、缓存、限流）。所以：

> **红石引擎本身必须是可替换服务**，默认原版实现也是一个 T0 插件（`qexed.redstone.vanilla`）；优化插件可以替换它，或在它前后挂中间件。

### 16.2 三个切入档位

| 档位 | 接口 | 能做什么 | 风险/性能 |
|---|---|---|---|
| A 中间件 | `RedstoneMiddleware`（有序链） | 邻居更新去重/合并、计划刻去重、限流/预算、审计统计、dry-run | 不改核心语义则安全；能直接看到批量更新数组；适合 WASM/T1 |
| B 完整引擎替换 | `RedstoneEngine` 服务 | 换传播算法（Alternate Current 等）、增量传播、wire 缓存、并行/分片、数据结构重写 | 能力最大；需兼容性测试、预算、回退；推荐 T1 原生或 T0 |
| C 组件级 | 方块行为槽（`signal_query_batch` / `neighbor_update_batch` / `tick_batch`） | 自定义红石元件 | 前文 15.5 已有 |

中间件与完整引擎可组合：优化插件通常是「中间件做去重/预算 + 可选引擎替换」。

### 16.3 `RedstoneEngine` 契约草案

```rust
pub trait RedstoneEngine: Send + Sync {
    /// 世界方块状态变化（玩家/插件/自然）进入引擎；引擎更新派生状态并产出命令。
    fn on_world_change(&self, ctx: &mut EngineCtx, batch: &[BlockChange]);
    /// 邻居更新扇出：引擎决定传播，输出 SetBlock/SetPower/NotifyNeighbors/ScheduleTick 命令。
    fn on_neighbor_updates(&self, ctx: &mut EngineCtx, batch: &mut [NeighborUpdate]);
    /// 每 tick：处理计划刻/级联/超时预算；输出命令。
    fn tick(&self, ctx: &mut EngineCtx, tick: u64);
    /// 功率查询（比较器/活塞/红石灯/漏斗等系统都走这里）。
    fn query_power(&self, ctx: &EngineCtx, batch: &mut [PowerQuery]);
    /// 交换/回退用：导出与导入引擎无关的派生状态（可选，计划刻归内核）。
    fn export_state(&self) -> Option<Box<[u8]>> { None }
    fn import_state(&self, _state: &[u8]) -> bool { false }
    fn reset(&self, ctx: &mut EngineCtx) {}
}
```

规则：
- **世界方块状态是唯一真相**（内核 `WorldBlocks` 持有）；引擎只持有派生状态（功率、连接缓存、脏集合），**通过 `EngineCtx` 只读快照 + 写命令缓冲**工作，不直接改世界。
- **单权威**：所有系统查询红石功率必须走 `RedstoneEngine` 服务；替换引擎后查询语义一致，不读引擎内部字段。
- **内核不做红石逻辑**：世界变化 → 通知引擎 → 引擎产出 `SetBlock`/`NotifyNeighbors` 命令 → 内核阶段末应用 → 再通知引擎（带 `origin/seq`），避免双扇出与死循环；级联步数受每 tick 预算上限约束。
- **计划刻队列归内核**（时间轮 + 持久化），引擎通过 API 增删查；这样引擎热切换/回退时队列不丢。
- 引擎实例按插件归属；同一时刻单实例单写者（或按区域实例池）；命令按 `(tick, region, seq)` 排序保证确定性。

### 16.4 常见优化手段 → 对应 API 需求

| 优化手段 | 需要的 API |
|---|---|
| 邻居更新去重/合并（同 tick 同位置同类型） | 中间件 `filter_neighbor_updates`、批量 `NeighborUpdate[]` |
| 增量传播（只重算受影响子图/wire 组件缓存/强连通分量） | 引擎 `on_world_change` 精确失效通知 + 批量方块读 |
| Alternate Current（DFS 替代 BFS、减少重复评估） | 完整引擎替换；兼容档 `alternate-current` |
| 计划刻优化（时间轮/桶、同位置去重、惰性唤醒） | 内核计划刻 API + 中间件 `filter_scheduled_ticks` |
| 限流/预算（每 tick 最大更新数、远距降频/休眠） | 引擎/中间件配置 + `RedstoneStats`；必须声明语义档位 |
| SoA 功率数组、位掩码邻居、密集索引 | 引擎内部自由实现；对外批量查询数组 |
| 区域并行（区域内独立子图；跨区域延迟命令） | 区域单写者 + 命令缓冲 + 确定性排序 |
| 缓存与精确失效 | 区块加载/卸载/方块变化批量通知（15.4） |
| 审计/追踪/回放 | `RedstoneStats`、`RedstoneTrace` 可选开启、差分测试框架 |

中间件接口：

```rust
pub trait RedstoneMiddleware: Send + Sync {
    fn filter_neighbor_updates(&self, ctx: &MiddlewareCtx, updates: &mut Vec<NeighborUpdate>);
    fn filter_scheduled_ticks(&self, ctx: &MiddlewareCtx, ticks: &mut Vec<ScheduledTick>);
    fn on_tick_end(&self, ctx: &MiddlewareCtx, stats: &RedstoneStats);
}
```

按优先级排序执行；只允许修改批量数组/产生命令，不可直接读世界；`dry-run/audit` 模式只记录「将会丢弃/合并多少」，便于验证与调参。

### 16.5 运行时档位选择

- **T1 原生：完整引擎替换首选**——直接拿 `&mut [T]` 批量视图、零拷贝、可按区域并行。
- **T2 WASM**：
  - 中间件/策略/配置/审计：完全可行，批量数组进线性内存，每 tick 一次调用。
  - 完整引擎替换：**仅当走整块快照批量 ABI**（宿主把区域方块/红石派生状态/计划刻批量写入 guest 线性内存，guest 计算后返回命令批）才可行；任何「逐方块宿主 import 查询」都会把性能吃光；跨区域/任意世界查询会迫使大量 host 调用，因此建议 WASM 引擎限定在区域局部或只做中间件；受 fuel/epoch 与预算约束。
- **T3 JVM**：不适合做红石引擎（逐方块 JNI 不可行）；只能做低频配置/统计/管理。
- **T0**：第一方可直接内置「vanilla-optimized」模式作为默认优化引擎，第三方插件可替换/覆盖。

### 16.6 兼容性、确定性与回退

- **兼容档位**：`strict-vanilla`（必须通过 golden 差分测试）、`alternate-current`（文档化差异，类似 Paper 选项）、`custom`（允许自定义语义，仅服主显式启用）。
- **差分测试框架**：同一世界 + 脚本化输入（红石装置语料：中继器/比较器/观察者/活塞/准连接/0-tick/更新顺序/跨区块线路），记录可观察事件序列（方块变化、功率查询、计划刻、音效/粒子）与 tick；对比 vanilla 引擎与优化引擎；按档位声明允许差异。先跑 `dry-run` 统计合并/丢弃量，再开真实替换。
- **确定性**：引擎内禁止 HashMap 迭代顺序影响结果；并行仅区域内；跨区域命令固定排序；异步预计算不得改变当 tick 结果（否则标记非确定模式）。
- **热切换/回退**：tick 边界静默；计划刻队列在内核可导出/导入；派生状态可丢弃重建（按区域从世界方块状态惰性重算）；插件超时/陷阱/错误 → 自动切回 vanilla 引擎并记录；插件禁用时同流程。
- **看门狗**：引擎每 tick 预算与总耗时统计；超预算告警/降级/回退。

### 16.7 验收基准（草案）

- 严格档：装置语料事件序列 100% 一致。
- 性能：10k 活跃红石元件 / 1k 更新每 tick 场景，优化插件邻居更新数下降 ≥ 5×、tick 耗时 ≤ 2 ms（8 核基准机）；输出 updates、dedup ratio、max cascade、time。
- 回退：注入超时/panic，服务端 1 tick 内切回 vanilla 并继续运行，世界状态一致。

### 16.8 通用化：不只红石

同一模式可推广到所有性能优化插件：**内核定义可替换引擎服务 + 中间件管线 + 行为槽**。例如：
- 实体 AI/寻路引擎（默认流场 T0 插件，可换 T1 原生寻路）；
- 区块生成引擎（`qexed_world` 作为默认 T0 插件，可替换/并行化）；
- 流体/方块刻/容器批处理引擎；
- 网络压缩/分包策略（每连接中间件）。

原则不变：引擎接口以「批量快照 + 命令缓冲 + 确定性 + 可回退」为核心，性能优化插件才能安全地替换热路径而不是被挡在边界外。

---

## 17. 附录：MC 插件市场全景、Pumpkin 对照与 SDK 合理性审查

> 调研时间 2026-12-24，参考 Pumpkin-MC/Pumpkin master 的 `crates/pumpkin-plugin-wit/v0.2/*.wit`、`crates/pumpkin-core/src/plugin/*`、`crates/pumpkin-wasm-host/src/plugin.rs`（本地副本 `%TEMP%\opencode\pumpkin`）。

### 17.1 现有 MC 插件/扩展市场全景

| 生态 | 形态 | API 风格 | 市场占比/特点 | 对 qexed SDK 的硬约束 |
|---|---|---|---|---|
| Bukkit / Spigot / Paper / Purpur | JVM 插件 jar + `plugin.yml` | OOP 句柄（Player/World/Block/Entity/ItemStack/Inventory）+ 事件 + 调度器 + 命令/权限 + YAML 配置 | **最大生态**（数万插件：经济、领地、聊天、反作弊、RPG、小游戏、箱子菜单、计分板、全息、NPC、任务、商店、公会、地皮、战斗、掉落、传送、家园、副本、协议扩展） | Bukkit 桥必须做，且要覆盖事件/调度器/配置/命令/权限/物品/方块/实体/背包/计分板/BossBar/文本/粒子/声音；它是 T3 兼容层，不是 10k 热路径 |
| Folia / Paper 区域线程 | JVM + 区域调度器 | 同 Bukkit + RegionScheduler/EntityScheduler | 增长中，但大量插件未适配 | 我们的区域并行语义要文档化；可提供 Folia 风格区域调度 API 作为可选桥接 |
| Fabric | 客户端/服务端模组 + Mixins | 直接调原版类 + Fabric API 事件 | 版本跟进最快、模组生态大 | 插件不得依赖原版内部类；用版本化事件/API + 数据包/资源包替代 Mixin；明确服务端 mod 与插件边界 |
| Forge / NeoForge | 模组加载器 | 注册表（DeferredRegister）+ 事件总线 + Capability + 数据组件 | **内容扩展最强**（方块/物品/实体/维度/配方/附魔/群系/能力） | 自定义注册表必须支持声明式注册、依赖/标签、数据驱动、跨插件引用；能力/数据组件模型对齐 1.20.5+ data components |
| Sponge | SpongeAPI + 实现 | 事件 + DataManipulator + 注册表 | 设计干净但生态小 | 数据组件/不可变值对象/事件语义可参考 |
| Minestom | Java 服务端库（无 Bukkit 包袱） | 事件 + Instance/Entity OOP | 现代、可控、性能较好 | 证明「内核小 + 插件实现玩法」可行；但 OOP 模型不能作为性能层唯一形态 |
| Velocity / BungeeCord / Waterfall | 代理插件 | 事件/命令/调度/插件消息 | 跨服生态刚需 | 需要 IPC、插件消息通道、代理兼容事件（登录/切换/踢出/转发） |
| KubeJS / Skript / CraftScript | 脚本 | 事件/脚本 + 数据驱动 | 低门槛、热更新、服务器管理员最爱 | T4 脚本层定位正确；数据驱动配置优先；脚本不进热循环 |
| Datapacks | JSON/函数/谓词/战利品表/配方/标签 | 声明式 | 原版兼容、可热重载、零代码 | 自定义注册表/行为应优先兼容 datapack 语义与目录布局；数据包热重载走快照切换 |
| Bedrock Addons（行为包/资源包/脚本） | JSON + JS | 事件 + 数据 | 跨平台（若支持基岩版） | 若要支持基岩版需单独 API 层（Pumpkin 已有 bedrock-packets/forms），否则明确只做 Java |
| 分发/市场 | 签名、付费、版本兼容、依赖 | — | 商业插件市场刚需 | 插件清单、签名/来源校验、API 版本范围、协议版本范围、依赖拓扑、市场元数据 |

市场结论：
1. **覆盖面决定生态**：Bukkit/Paper 事件与对象模型是事实标准；Forge/Fabric 的注册表与数据组件是内容扩展事实标准；数据包/脚本是低门槛事实标准。SDK 若只提供 Rust 批量 ABI，只能服务少数性能/系统插件，无法承接现有市场。
2. **性能与兼容天然分层**：市场 90% 插件是低频事件/命令/配置/经济/聊天/领地/GUI 类，逐事件 OOP API 足够；10k 实体/红石优化/自定义引擎/批量熔炉属于少数高要求场景，必须批量 ABI + 可替换引擎。
3. **跨版本是常态**：插件按 MC 版本分支（1.8 PvP、1.12 科技、1.20+ 数据组件）；SDK 必须暴露协议版本/能力查询与包级事件，并把 54 协议差异封在转译层。
4. **热重载/依赖/权限/签名/管理命令**是服主选型硬指标，不是可选项。

### 17.2 Pumpkin SDK 解剖（v0.2.1，2026-12 现状）

**形态**：插件 = WASM Component（WIT 类型化接口，`wit-bindgen` 多语言绑定）+ 可选原生 `cdylib`（`libloading`）。

**加载器与生命周期**（`crates/pumpkin-core/src/plugin/loader`、`mod.rs`、`reloading.rs`）：
- `PluginLoader` trait：`load`（返回 `Arc<dyn Plugin>` + `PluginMetadata` + loader data）、`can_load`（按扩展名）、`unload`、`can_unload`（Windows 原生返回 false）、`is_signed`、`on_tick`、`binding_language`。
- `PluginManager`：`load_plugins`/`try_load_plugin`/`reload_all_plugins`/`unload`/`tick_loaders`/`start_watcher`（`notify` 监听 `.wasm` 热重载）/`PluginState`/`PluginStatus`/`PluginEntry`/`wait_for_plugin`/`wait_for_all_plugins`；加载失败保留 `inactive` 记录并重试；卸载时处理 `LibraryInUse`/`CommandsResident`（保留库到重启）。
- 版本校验：`PLUGIN_API_VERSION: u32 = 16`；WASM 侧按 WIT package 版本（`pumpkin:plugin@0.2.1`，v0.1/v0.2 并存）分派；`scan_component_names` 在编译前从组件导出读取 metadata 版本 + `producers` 语言识别（Rust/C/C++/Go/C#/Python/JS/Java…）。
- 缓存：组件 AOT 缓存（`cache.rs` + `calculate_hash_for_bytes`）。
- 权限（`permissions.rs`）：`network.dns/tcp/udp/connect/bind/loopback/outbound`、`http.outbound`、`fs.read.data`/`fs.write.data`（仅插件数据目录）、`sys.env`（可前缀）、`sys.info.{cpu,ram,os}`、`server.shutdown`；加载前确认/缓存决策。
- 市场/签名：`context.get-marketplace-metadata()`（marketplace URL、plugin/dev/user id、license key、paid 标记）；`is_signed` 钩子。

**WIT 接口面**（v0.2 目录共 48 个 `.wit`）：
- 核心导出（`plugin.wit`）：`init-plugin`、`on-load`(async)、`on-unload`(async)、`metadata`、`handle-event`(async)、`handle-command`(async)、`handle-command-suggestion`、`handle-task`(async)、`handle-ipc-message`(async)、`handle-ai-goal-can-start/should-continue/start/tick/stop`(async，逐实体)、`handle-generate-phase`(async，`chunk-buffer` 可写 16×16 列)、`gametest-callbacks`。
- 宿主导入（约 40 个接口）：`logging`、`gui`、`scoreboard`、`server`、`text`、`command`、`context`、`i18n`、`scheduler`、`world`、`entity`、`boss-bar`、`forms`（Bedrock）、`java-dialogs`、`status-effect`、`block-entity`、`ipc`、`attributes`、`player`、`advancement`、`recipe`、`inventory`、`datapack`、`enchantments`、`damage-types`、`screens`、`statistics`、`display`、`game-rules`、`game-events`、`potions`、`entity-statuses`、`gametest`。
- 事件：`event.wit` 约 98 KB，**290 个事件 record** + `event-type` enum（约 300 项：玩家/方块/实体/容器/熔炉/酿造/红石/载具/结构/世界/协议包 `packet-received/sent`、`java-connection-packet-*`、`bedrock-connection-packet-*`、`server-tick-start/end`、`async-structure-*`、`entities-load/unload` 等）；`event-priority`（highest..lowest）；blocking handler 可写、non-blocking 只读；`context.register-event(handler-id, event-type, priority, blocking)`。
- 世界/实体：`world.wit` 约 59 KB、356 个函数；`entity`/`living-entity`/`mob` 资源句柄（`get-position`、`set-velocity`、`get-nearby-entities -> list<entity>`、`get-entities-in-box`、`teleport`(async)、`navigate-to-pos`、`add-ai-goal`、`add-custom-ai-goal`…）；`%world` 资源逐调用 `get-block-state-id`/`set-block-state`(async)/`break-block`(async)/`spawn-entity`(async)/`get-block-entity-nbt`/`play-sound`/`spawn-particle`/`create-explosion`(async) 等；注册表查询 `get-block-by-name`/`is-block-in-tag`/`get-blocks-in-tag` 等。
- 命令：`command-node` 资源树（literal/argument、argument-type 约 40 种原版参数类型）、`consumed-args`、`suggestion-request`、`command-error`。
- 调度器：`schedule-delayed-task`/`schedule-repeating-task`/`cancel-task`（handler-id 回调 `handle-task`）。
- IPC：`ipc-message`、`plugin-id`、`handle-ipc-message`。
- 跨版本：`context.register-java-versions(list<java-minecraft-version>)`、`register-bedrock-versions(list<u32>)`——插件可在连接/包事件里自行翻译其他协议版本。

**事件分发实现**（`plugin/mod.rs`）：
- `handlers: ArcSwap<HashMap<&'static str, Vec<Arc<dyn DynEventHandler>>>>`（rcu 更新）；`fire<E>` 先 `load()` 查表，**无 handler 直接返回**；blocking handler 顺序 `await`（独占写锁），non-blocking `join_all` 并发（只读锁）；`fire_blocking` 在 tokio runtime 内 `block_in_place`。
- 事件/命令/任务/AI goal 回调都是 `async`，经 wasmtime 组件调用。

**Pumpkin 做对了什么（应借鉴）**：
1. 用 WIT 组件模型做**版本化、类型化、多语言**的 SDK 契约（`@since` + package 版本 + metadata 预扫描），工具链成熟（`wit-bindgen`、`cargo-component`、componentize-*）。
2. `PluginLoader` 抽象 + WASM/原生双后端 + AOT 缓存 + 热重载 watcher + 加载失败重试/状态机 + 不可卸载库保留策略。
3. 权限清单 + 签名/市场元数据 + 插件数据目录隔离。
4. 极宽的事件面（~300 事件，含协议包事件与 tick 前后事件）与基础服务面（命令/调度/IPC/GUI/计分板/BossBar/文本/显示实体/数据包查询/配方/附魔/属性/药水/统计/游戏规则）。
5. 跨版本插件注册（`register-java-versions`）与 Bedrock 支持。
6. AI「内置 goal 列表 + 自定义 goal」双层模式；`context` 里 `register-event` 只按 handler-id 回调，宿主统一调度。

**Pumpkin 的局限（我们不能照抄）**：
1. **粒度是逐事件/逐实体 OOP 调用**：`handle-event` 每事件一次 async 组件调用；`handle-ai-goal-tick` 每实体每 tick 一次 async 调用；`entity.get-nearby-entities` 返回 `list<entity>`；`world.set-block-state` 逐方块 async。10k 僵尸 = 20 万次/秒组件调用 + 资源句柄分配，必然掉 TPS。
2. **纯组件模型承载热路径**：canonical ABI 逐字段编解码、`list`/`resource` 表操作，冷接口很好，热循环开销大；无核心模块批量 ABI。
3. **async 事件回调**：每次调用创建 future、非阻塞 handler `join_all` 并发（顺序不确定）；没有 tick 线程同步批量路径。
4. **无批量事件/订阅表拍平**：事件表按 `&'static str` 哈希 + `Vec` 逐个调用，无“整批实体/方块变化/红石净变化”形态。
5. **无引擎替换/性能优化插件模型**：红石/寻路/区块生成是内置实现，插件只能加 goal/生成阶段/监听事件；没有兼容档、差分测试、回退、预算隔离。
6. **权限仅宿主能力**：缺世界区域读写、注册表写、热事件订阅预算、协议包注入等细粒度权限；无每插件 tick 预算看门狗。
7. **原生 ABI 是 Rust trait object 跨 dylib**（`Box<dyn Plugin>` + `PUMPKIN_API_VERSION` u32），要求宿主与插件同编译器/Rust ABI，脆弱。
8. **API 偏 OOP 句柄**，对 Rust 侧资源生命周期/性能要求高；缺少数据驱动 AI/行为树与批量数据视图。

### 17.3 我们的 SDK 设计合理性审查

**合理/应坚持**：
- 极小内核 + T0–T4 分层运行时，与市场现实（JVM 兼容层 / 原生高性能 / WASM 沙箱 / 脚本低门槛）一致。
- 冷热分离、批量切片 ABI、解析期拍平、`RawId` 稠密数组、ArcSwap 快照、区域单写者 + 延迟命令 + 确定性排序——直击 5 个性能场景，Pumpkin 未解决。
- 可替换引擎服务 + 中间件 + 兼容档 + 差分测试 + 回退，是相对现有市场（Bukkit/Fabric/Forge 都做不到）的差异化。
- 协议代际能力矩阵、注册表命名空间持久化、资源包合并，符合跨版本市场现实。
- 插件清单/依赖/权限/预算/签名/热重载/看门狗方向正确（需补产品化细节）。

**不足/必须修正**：
1. **只有“高性能层”，缺“易用层”SDK**：现稿以 Rust trait / 批量切片 / WIT 冷接口为主，普通插件作者（Bukkit/脚本背景）无法上手。必须做**双层 SDK**（见 17.4）。
2. **事件与 API 面覆盖不足**：现稿只列了事件分类，未给出像 Pumpkin 那样的事件清单/字段/优先级/取消语义；缺协议包事件、tick 前后事件、GUI/计分板/BossBar/文本/显示实体/配方/附魔/属性/药水/统计/游戏规则/数据包查询等“市场插件天天用”的 API。
3. **Bukkit 语义映射未落到接口**：事件名/优先级/`ignoreCancelled`/`EventCancelled`、调度器（sync/async/delayed/repeating/区域）、`plugin.yml` 命令/权限/依赖、YAML 配置、Vault/PlaceholderAPI 最小桥接、ClassLoader 隔离、Folia 差异、NMS 拒绝策略都需成表。
4. **版本/清单/分发/管理不完整**：API 版本协商（semver 范围、WIT/native/JVM bridge 版本）、插件清单字段（authors/website/license/dependencies/softdepend/loadbefore/api-version/protocol-versions/minecraft-versions/permissions/commands/config）、签名/来源校验、市场元数据、加载状态机/失败重试/`/plugins` 管理命令、不可卸载库保留策略。
5. **热重载边界要写死**：WASM 实例可重建；原生不卸载（Windows 锁 DLL）；JVM ClassLoader 尽力卸载；被引用服务/事件/命令需等引用释放或保留到重启（借鉴 `LibraryInUse`/`CommandsResident`）。
6. **权限过粗**：需要世界区域读写、注册表写、事件订阅（热事件需显式声明并计预算）、协议包注入、网络/文件/系统/IPC/资源包等细粒度能力；每插件 tick 预算/内存/调用数/未完成请求上限；WASM fuel/epoch、JVM 看门狗。
7. **“万物皆插件”边界要写死**：tick 主循环/阶段栅栏、区域所有权、分配器、帧编解码热路径、注册表 RawId 分配/快照、热事件分发、时间轮、命令缓冲应用、确定性排序、看门狗**不可插件化**；否则插件可破坏确定性与性能。
8. **多语言与工具链**：只给 Rust SDK 会限制生态；易用层建议走 WIT 组件模型（多语言）+ 生成绑定，高性能层走核心模块批量 ABI（Rust/C 为主，组件内嵌批量内存接口）。需要 `qexed-plugin new` 模板、ABI 版本检查、打包/签名、WIT 文档生成。
9. **缺少示例与基准验证 SDK**：至少 3 个参考插件（Bukkit 风格易用层插件；10k 僵尸 T0/T1/WASM 三版本批量 AI；红石去重中间件 + 差分测试）来证明 SDK 可用且达标。
10. **AI 覆盖模型与市场习惯的衔接**：市场（Bukkit NMS / Forge goal / Pumpkin goal）习惯“添加/替换 goal 列表”；我们的行为槽需提供 `add_goal/remove_goal/replace_goal` 的声明式 API，编译期拍平到批量表，避免插件作者直接写 SoA。
11. **代理/跨服/IPC/Bedrock**：代理生态需要插件消息/IPC；Bedrock 若支持需单独 API 层，否则明确范围。
12. **协议包级事件**：反作弊/自定义 GUI/协议扩展依赖 raw packet 事件；需提供 T0/T1 级包钩子（批量/每连接中间件）而非逐包 WASM 回调。

### 17.4 结论与修订：双层 SDK（Friendly + Core）+ Bukkit Bridge

**结论**：现稿大方向合理，且在性能/引擎替换/批量 ABI 上强于 Pumpkin；但作为“面向 MC 市场全部插件”的 SDK 不合理——**只有高性能层，没有易用层与足够宽的事件/API 面，也没有产品化的版本/权限/分发/管理**。直接按现稿实现会出现“性能很强但生态写不了插件”。

修订后的 SDK 分层：

```
┌─────────────────────────────────────────────────────────────┐
│ 生态层                                                       │
│  Bukkit/Paper 桥 (T3 JVM)  │ 脚本 (T4) │ 数据包/资源包 │ 原生/WASM 第三方 │
├─────────────────────────────────────────────────────────────┤
│ Friendly SDK（易用层，WIT 组件模型 / 多语言 / OOP 句柄）      │
│  Player/World/Entity/Block/Inventory/ItemStack/Text/         │
│  Scoreboard/BossBar/GUI/Command/Permission/Scheduler/Config/ │
│  Event(290+ 清单, priority, cancel, ignoreCancelled)/IPC     │
│  → 内部翻译为内核命令/批量操作；热路径自动合并/降频/拒绝逐实体  │
├─────────────────────────────────────────────────────────────┤
│ Core SDK（高性能层，核心模块批量 ABI + 原生 C ABI/abi_stable）│
│  批量切片、命令缓冲、订阅表、行为槽、可替换引擎、注册表写、     │
│  协议包中间件、确定性命令、预算/看门狗                        │
├─────────────────────────────────────────────────────────────┤
│ Kernel（不可插件化）：tick 阶段栅栏/区域所有权/内存/帧编解码/   │
│  注册表 RawId/时间轮/命令应用/确定性排序/看门狗/连接管理        │
└─────────────────────────────────────────────────────────────┘
```

**借鉴 Pumpkin（抄）**：
- WIT 组件模型 + `@since`/package 版本 + metadata 预扫描 + AOT 缓存；
- `PluginLoader` trait（WASM/native/JVM/script）+ 状态机 + 失败重试 + 热重载 watcher + 不可卸载保留；
- 权限清单（fs/network/env/sys/server.shutdown + 我们的世界/注册表/热事件预算扩展）；
- 签名/市场元数据/插件数据目录；
- 事件清单与字段规范（以 Pumpkin 290 事件 + Bukkit 事件为底表，映射到统一内部事件）；
- 命令树/参数类型/补全、调度器、IPC、GUI/计分板/BossBar/文本/显示实体/数据包查询/配方/附魔/属性/药水/统计/游戏规则；
- 跨版本翻译插件注册 + 协议包事件（改为连接级中间件/批量）；
- 内置 goal + 自定义 goal 双层 AI 模式（改为声明式 goal + 解析期拍平 + 批量 tick）。

**不照抄 Pumpkin（避坑）**：
- 逐事件/逐实体 async WASM 调用不作唯一/默认热路径模型；
- 纯组件模型不承载热循环（组件模型只做 Friendly SDK/冷接口）；
- 实体/世界 API 不只有逐调用句柄，必须同时有批量视图；
- 不放弃可替换引擎/兼容档/差分测试/回退；
- 权限不只有宿主能力，必须有世界/注册表/热事件预算/协议注入；
- 原生 ABI 不用 Rust trait object 跨 dylib，走版本化 C ABI/abi_stable + 布局校验。

**落地优先级调整**：
1. 先定**统一内部事件/服务模型**（事件清单、字段、优先级/取消、批量形态；服务接口清单），这是 Friendly/Core/Bukkit 三层的共同底座。
2. 先做 **Core SDK**（批量 ABI、行为槽、引擎服务、注册表、调度/命令缓冲）与 3 个基准插件，证明 5 个性能场景。
3. 同时做 **Friendly SDK 最小面**（WIT 组件模型：事件、命令、调度、配置、世界/实体/背包/文本/计分板/BossBar 查询与操作、数据文件夹、IPC），覆盖 90% 市场插件需求；在 Friendly 层加“热路径护栏”（逐实体 tick 回调需显式开启并计预算，默认合并/降频）。
4. 再做 **Bukkit Bridge**（基于 Friendly SDK 实现 `org.bukkit.*`/Paper 子集 + Vault/PlaceholderAPI 最小桥接 + Folia 区域调度器可选 + NMS 明确拒绝）。
5. 最后做自定义注册表网络同步/资源包/签名分发/管理命令。

### 17.5 待决策（新增）

8. Friendly SDK 是否采用 WIT 组件模型（多语言、开发成本高但生态大），还是先只提供 Rust 宿主 SDK + 后续补 WIT？
9. 是否把 Bukkit 事件/对象模型作为 Friendly SDK 的一等参考（即 Friendly API 尽量贴近 Bukkit 命名与语义），还是保持 qexed 自有命名再映射？
10. 是否需要协议包级事件（raw packet）以及其运行时档位（仅 T0/T1 中间件，还是 T2 WASM 批量）？
11. 是否支持 Bedrock/代理生态，还是明确只做 Java 服务端？
12. 插件分发是否要签名/市场元数据/付费校验（Pumpkin 已有），还是先做本地清单 + 哈希校验？

---

## 18. 现有代码 hook 落地清单（Stage 0，2026-12-24）

本轮只预留默认零行为变化的扩展点，不实现完整插件加载器；所有钩子默认 Noop/None，54 协议行为与既有测试零回退。

| 位置 | 钩子 / 扩展点 | 默认行为 | 测试 |
|---|---|---|---|
| `crates/kernel/qexed_kernel` | `PluginManifest`（TOML/校验/能力清单）、`Plugin`/`PluginHost`（拓扑启用/禁用/回滚/失败重试）、`ServiceRegistry`（`dyn Trait` 服务）、`EventBus` + `HotEventTable<T>` + `SubscriptionMask`、`Scheduler`（6 阶段固定栅栏、`SystemDescriptor`/`DataAccess`/`CommandQueue`）、`Registry<T>`（只追加 `RawId`/freeze/快照）、`EngineSlot<T>`（Compatibility/Optimized/Differential + fallback）、`ChunkSource`/`RedstoneEngine`/`RedstoneMiddleware`/`PathPlanner`/`BehaviorTable`/`DamagePipeline`、`PluginBudget`、`PluginPaths` | 未被调用即无副作用 | `cargo test -p qexed_kernel` 14 passed |
| `crates/network/qexed_network/src/hook.rs`、`state.rs` | `PacketHook::{on_outbound,on_inbound}`（`Ok(None)` 丢帧）、`ConnectionState::{packet_hook,set_packet_hook,clear_packet_hook}`；出站 `hook → translator`，入站 `translator → hook` | `None` 直通 | `tests/packet_hook.rs` 4 passed |
| `crates/status/qexed_status/src/hooks.rs` | `StatusHooks::{on_status_response,on_ping}`、`handle_status_with_hooks` | `NoopStatusHooks` | `tests/status_hooks.rs` 3 passed |
| `crates/status/qexed_login/src/hooks.rs` | `LoginHooks::{on_login_begin,on_username,on_profile,on_login_success,on_login_error}`、`handle_login_with_hooks` | `NoopLoginHooks` | `tests/login_hooks.rs` 3 passed |
| `crates/status/qexed_configuration/src/hooks.rs` | `ConfigurationHooks::{server_brand,on_outbound_frame,on_inbound_frame}`、`handle_configuration_with_hooks`（779 权威语义，版本转译仍由 translator 完成） | `NoopConfigurationHooks` | `tests/configuration_hooks.rs` 2 passed |
| `crates/status/qexed_play/src/hooks.rs` | `PlayHooks::{on_play_enter,tick_interval,on_tick,on_clientbound,on_serverbound,on_play_exit}`、`handle_play_with_hooks` | `NoopPlayHooks`（`tick_interval=None`，保持原阻塞读取 + `io_timeout`） | `tests/play_hooks.rs` 2 passed |
| `crates/status/qexed_door/src/hooks.rs` | `ConnectionHooks::{on_connection_open,on_handshake,on_connection_close,packet_hook,status_hooks,login_hooks,configuration_hooks,play_hooks}`、`Door::bind_with_hooks`、`handle_connection_with_hooks` | `NoopConnectionHooks` | `tests/connection_hooks.rs` 2 passed |
| `crates/world/qexed_world/src/hooks.rs` | `ChunkGenerationHook::{on_chunk_generated,on_chunk_decorated}`、`World::{set_hook,clear_hook}` | `hook=None` 输出逐字节不变 | `tests/chunk_hooks.rs` 1 passed |
| `crates/config/qexed_config/src/config_path.rs` | `plugin_root_at` / `plugin_config_file_at` / `plugin_data_dir_at`（`plugins/<id>/{config,data}`，拒绝路径穿越） | 纯路径推导 | 单测 2 passed |
| `crates/status/qexed_translate/src/chain.rs` | `TranslationChain::replace_step_shared`（插件注入 `Arc<dyn ProtocolStep>`），模块文档说明插件扩展点；连接级包改写走 `PacketHook` | 默认 Identity 链不变 | `tests/chain.rs` 9 passed |

验证证据：`cargo check --workspace --all-targets` = 0；`cargo test --workspace` = 0（0 failed，日志 `C:\Users\12198\AppData\Local\Temp\opencode\workspace_test_hooks.log`）。

后续阶段（未做）：按 §17.4 优先级实现统一内部事件/服务模型 → Core SDK 批量 ABI/行为槽/引擎服务/注册表/调度与命令缓冲 → Friendly SDK 最小面（WIT 组件模型）→ Bukkit Bridge → 自定义注册表同步/签名分发。

---

## 19. 插件系统 v1 落地（T0 静态运行时，2026-12-24）

本轮在 §18 hook 预留基础上实现可用的 T0 静态插件运行时：插件发现/加载、多插件钩子聚合、统一冷事件、示例插件与插件化服务端入口；54 协议默认行为零回退。

### 19.1 新增 crate

| crate | 职责 |
|---|---|
| `crates/plugin/qexed_plugin` | `HookRegistry`（多插件钩子聚合 + `ConnectionHooks` 实现 + 冷事件发布）、`PluginLoader`/`StaticLoader`（`plugins/*/plugin.toml` 发现 + 工厂/内建清单 + 错误收集）、`PluginManager`/`LoadReport`（发现→加载→拓扑启用→退出清理） |
| `crates/plugin/qexed_plugin_example` | 示例 T0 插件 `qexed.example`：连接/Status/登录/Play 统计、Status JSON `qexed_example` 字段、brand `qexed-example`、内嵌 `plugin.toml`、`on_cleanup` 回滚 |
| `crates/plugin/qexed_server` | 插件化服务端入口：`QEXED_ROOT`（默认 `.`）/`QEXED_PLUGINS_DIR`（默认 `<root>/plugins`）、注册内建示例插件、加载失败仅记录不中断、`Door::bind_with_hooks(Arc::new(manager.hooks()))`、退出 `manager.shutdown()` |

### 19.2 内核补强（`qexed_kernel`）

- `PluginContext` 跟踪 `provided` 服务、`systems`、`subscriptions`、`cleanups`；插件启用失败/禁用/卸载时回滚（cleanup 逆序执行 → 取消冷事件订阅 → 注销 tick 系统 → 移除服务）。
- `Scheduler::unregister` / `KernelShared::unregister_system`；`PluginHost::{disable_all,unload_all}`（逆依赖拓扑顺序）。
- 禁用后 `registered` 重置：重新启用会重新执行 `on_register`；`Failed` 重试同样从头执行。
- `qexed_kernel::events`：统一内部事件 `ConnectionOpened`/`HandshakeReceived`/`ConnectionClosed`/`LoginSucceeded`/`LoginFailed`/`PlayEntered`/`PlayExited`（`Event` 实现，走冷事件总线）。

### 19.3 钩子聚合语义（`HookRegistry`）

- 注册 API：`register_status`/`register_login`/`register_configuration`/`register_play`/`register_connection`（仅生命周期观测）/`register_packet_hook`，按插件 id upsert；`remove_plugin` 按插件 id 移除全部钩子；`clear` 清空。
- 顺序：按注册顺序依次调用；Login `on_login_begin` 首个 `Err(reason)` 立即拒绝；Configuration `server_brand` 后注册且非 `"qexed"` 者覆盖（`Cow` 返回），无覆盖时为 `"qexed"`；Play `tick_interval` 取最小正值，`on_tick` 帧按插件顺序拼接，`on_clientbound`/`on_serverbound` 任一返回 `false` 即丢弃（仍通知其余插件）；PacketHook 链式处理，任一 `Ok(None)` 即丢帧。
- 冷事件发布节点：连接 open/handshake/close、登录成功/失败（`LoginFailed.reason` 为 `LoginError` 显示文本）、Play enter/exit。
- 无任何钩子时 `packet_hook()` 与各阶段 `*_hooks()` 返回 `None`，保持 `Noop*` 零行为路径。

### 19.4 插件开发约定（T0）

1. `Plugin::on_register` 中 `let hooks = ctx.require::<HookRegistry>()?;`（`PluginManager::new` 已将 `HookRegistry` 注册为服务）；
2. 将实现各阶段钩子 trait 的共享状态（`Arc<T>`）注册到 `hooks`；
3. 通过 `ctx.on_cleanup(move || { hooks.remove_plugin(&id); })` 注册回滚回调；
4. 磁盘插件在 `<plugins_dir>/<dir>/plugin.toml` 声明清单（`runtime = "static"`），并在代码中通过 `StaticLoader::register(id, factory)` 注册工厂；内建插件用 `register_builtin(manifest, factory)`。

### 19.5 测试与证据

| 测试 | 结果 |
|---|---|
| `cargo test -p qexed_kernel` | 17 passed（新增失败回滚/重试/`disable_all`/`unload_all` 与统一事件测试） |
| `qexed_plugin` `tests/hooks.rs` | 5 passed（聚合顺序/拒绝/品牌/tick/包钩子链/冷事件/连接观测） |
| `qexed_plugin` `tests/manager.rs` | 3 passed（目录发现与清单错误、失败回滚与依赖阻断、重复 id/缺失依赖） |
| `qexed_plugin_example` `tests/example.rs` | 2 passed（钩子聚合与统计、经 `Door` 的真实 TCP Status/ping 端到端） |
| `cargo check --workspace --all-targets` | 0 |
| `cargo test --workspace` | 0（0 failed，日志 `C:\Users\12198\AppData\Local\Temp\opencode\workspace_test_m9.log`） |
| `cargo build -p qexed_server -p qexed_door` | 0 |

### 19.6 尚未实现（后续迭代）

- T1 原生 `cdylib`（版本化 C ABI/abi_stable）与 T2 WASM（wasmtime；核心模块批量 ABI + 组件模型冷接口）加载器；`PluginRuntime::Native/Wasm/Jvm/Script` 目前仅清单声明，无加载器会记录 `no plugin loader for runtime`。
- Core SDK 批量 ABI、行为槽/引擎服务接入 tick 循环（当前仓库尚无 Play tick/ECS/世界模拟循环）、热事件批量表与基准插件。
- 插件热重载 watcher、插件命令/配置/GUI、自定义注册表网络同步与签名分发。
- 运行期 `PluginManager` 未做并发共享封装（启动期加载与退出清理为独占；`HookRegistry` 为 `Clone` 共享且线程安全，可跨连接并发使用）。

---

## 20. Core SDK v1 与基准插件落地（2026-12-24）

本轮按 §17.4 优先级 2 落地 Core SDK 与 3 个基准插件，验证批量 ABI、行为槽覆盖、可替换引擎服务、注册表写与确定性命令缓冲；54 协议默认行为保持零回退。

### 20.1 新增 crate

| crate | 职责 |
|---|---|
| `crates/plugin/qexed_sdk_core` | Core SDK 门面 `CoreSdk`（`Clone` 共享）：`slot`（`SlotKind` 10 槽、`BehaviorOp::{Replace,Wrap,Add,Disable}`、优先级、同优先级 replace 冲突诊断、`MAX_WRAP_DEPTH=16`、解析期拍平 `FlatBehaviorTable` 按 `RawId * 10 + slot` 稠密索引）、`abi`（批量 ABI v1：16B header `QBA1`、`EntityRecord` 96B、`BlockRecord` 20B、缓冲复用编解码与格式校验）、`command`（`CommandBuffer`/`CoreCommand` FIFO 确定性命令，支持重入 apply）、`registry`（按 `Capabilities::allows_registry_write` 校验的只追加注册表写 API，方块/物品/实体/方块实体）、`furnace`（`FurnaceState`、`ActiveSet` 活跃位图、`FurnaceBatch`/`BlockEntityBatch` 批处理器，空闲零遍历）、`engine`（`EngineHub` 封装 ChunkSource/RedstoneEngine/PathPlanner 引擎槽 + 红石中间件链 + 热切换/回退/差分）、`remove_plugin` 回滚 |
| `crates/plugin/qexed_bench_plugins` | 3 个基准插件（`ZombiePlugin`、`FurnacePlugin`、`RedstonePlugin`，含内嵌 `manifests/*.toml`）+ `qexed_bench` 可执行基准工具 |

`qexed_plugin::PluginManager::new` 现将 `CoreSdk` 与 `HookRegistry` 一并注册为内核服务，并暴露 `core()`；退出 `shutdown()` 兜底调用 `core.clear_runtime()`。插件在 `on_register` 中 `ctx.require::<CoreSdk>()?` 取用，并在 `ctx.on_cleanup` 中 `CoreSdk::remove_plugin(&id)` 回滚行为槽、中间件、红石引擎切换与熔炉批处理器（注册表条目按只追加语义保留）。`CoreError` 实现 `Into<KernelError>` 以支持 `?`。

### 20.2 内核补强（`qexed_kernel`）

- `RedstoneMiddleware` 增加 `filter_scheduled_ticks` / `filter_signal_changes` 默认空操作方法，使中间件可在引擎执行前对区域批次做去重/合并/限流，而不破坏既有 `on_*` 观测实现。
- `BlockPos` 派生 `Default`（便于紧凑状态数组初始化）。

### 20.3 三个基准插件与 5 大性能场景覆盖

| 插件 | 覆盖场景 | 实现要点 |
|---|---|---|
| `qexed.bench.zombies` | 场景 1（1 万僵尸）+ 场景 5（行为槽） | 僵尸 RawId 注册 Spawn/Tick/Damage/TargetSelect 槽；批量 AI 处理整片 `&mut [EntityState]`，按实体 id 奇偶错峰、接近目标时向命令缓冲压 `Damage`，无逐实体回调/字符串查表 |
| `qexed.bench.furnaces` | 场景 4（100k 活跃熔炉 + 1M 空闲） | `FurnaceBatch` 活跃位图 + `BlockEntityBatch`，仅活跃项进入 tick 循环，空闲自动移出活跃集 |
| `qexed.bench.redstone` | 场景 3（自定义注册表）+ 场景 5（引擎替换） | 按 `Capabilities::registry.write = ["acme:*"]` 写入 `acme:redstone_optimizer`；`DedupMiddleware` 计划刻去重/限流；`OptimizedSignalEngine` 替换红石主引擎并提供差分/回退基线 |

热事件批量能力基于内核 `HotEventTable<T>`（按 RawId 稠密索引、整批回调，零逐实体 FFI），由 `qexed_bench hot-events` 度量。场景 2（Bukkit API 转译层）需要 JVM 桥接，当前仓库未提供，仍属未证明项（见 §20.6）。

### 20.4 基准数据（`qexed_bench all --strict`，release 构建）

| 场景 | 规模 | avg / tick | p99 / tick | 关键统计 |
|---|---|---|---|---|
| `zombies` | 10,000 实体 × 600 tick | 0.2273 ms | 0.5963 ms | 96B/entity 批量 ABI |
| `furnaces` | 100,000 活跃 + 1,000,000 空闲 × 600 tick | 0.5089 ms | 1.0472 ms | processed 20,100,000 / produced 100,000 / active_now 0 |
| `redstone` | 100 区域 × 128 计划刻 × 600 tick | 0.7817 ms | 1.2640 ms | signals 1,228,800 / deduped 5,222,400 / engine_ticks 2,457,600 |
| `hot-events` | 10,000 实体 × 600 tick | 0.0224 ms | 0.0484 ms | 整批回调，零逐实体 FFI |
| `registry-write` | 1,000 条目 | 0.728 us/entry | — | 能力清单校验 + 只追加 RawId |
| `registry-read` | 100,000 次 RawId 查表 | 3.26 ns/lookup | — | 满足 < 5 ns 目标 |
| `tick` | 6 阶段调度 + 10k AI + 10k 活跃熔炉 + 1024 ABI 往返 | 0.2269 ms | 0.4632 ms | 组合负载 |
| `empty-tick` | 空调度 + 未订阅 RawId 分发 | 0.0002 ms | 0.0003 ms | 约 0.3 µs，满足 < 1 µs Stage 0 门禁 |

`--strict` 为保守的 smoke 回归门禁（非设计文档 §5.7 中 8 核基准机的 20 TPS 硬件验收目标）；全部场景 `STRICT_OK`。

### 20.5 测试与证据

| 检查 | 结果 |
|---|---|
| `cargo test -p qexed_sdk_core -p qexed_kernel` | kernel 17 passed + sdk_core 11 passed（单测） |
| `cargo test -p qexed_sdk_core --test core_sdk` | 2 passed（门面行为拍平/回滚、注册表能力校验、引擎中间件/差分/回退、熔炉批处理） |
| `cargo test -p qexed_bench_plugins --all-targets` | 3 passed（经 `PluginManager` 加载/启用/清理、僵尸行为与 ABI 缓冲复用、熔炉与红石批次） |
| `qexed_plugin` `tests/manager.rs` | 4 passed（新增 CoreSdk 服务注册与 shutdown 清理） |
| `cargo check --workspace --all-targets` | 0 |
| `cargo test --workspace` | 0（0 failed） |
| `cargo build --release -p qexed_bench_plugins --bin qexed_bench` | 0 |

### 20.6 限制与后续

- 仓库仍无 Play tick/ECS/世界实体模拟循环，Core SDK 与基准插件通过独立数据切片 + `Scheduler` 调度器驱动验证，尚未接入真实服务端世界 tick；`qexed_server` 仍只加载示例插件（基准插件按需通过 `qexed_bench` 独立运行）。
- 场景 2（Bukkit API 转译层）与 T1 原生 `cdylib` / T2 WASM ABI 落地依赖 JVM 桥与原生/WASM 加载器，本轮未实现。
- 熔炉批处理 v1 仅覆盖熔炉单一状态切片；多类型方块实体表、自定义注册表网络同步/签名分发、热重载 watcher 留待后续迭代。

## 21. `qexed_world` 作为默认 T0 插件接入（2026-12-24）

按「`qexed_world` 作为插件接入，默认是原版地形」实现 M11：`qexed_world` 保持纯世界生成 crate，新增 `crates/plugin/qexed_world_plugin` T0 静态插件将其包装为内核 `dyn ChunkSource` 服务并安装为 `CoreSdk` 默认/回退区块引擎；`qexed_server` 内建注册该插件，启动即为原版地形，其他插件热替换后卸载即自动回退原版。

### 21.1 内核与 Core SDK 补强

- `qexed_kernel::EngineSlot::set_fallback`：引擎槽记录主引擎与回退引擎；`EngineHub` 新增 `chunk_owner` / `chunk_fallback_owner`、`install_chunk` / `switch_chunk` / `fallback_chunk`，并在 `remove_plugin` / `clear_runtime` 中按归属插件回滚主/回退归属。
- `CoreSdk` 暴露 `install_chunk` / `switch_chunk` / `fallback_chunk` / `chunk_source` / `chunk_fallback` / `chunk_mode` / `chunk_generation` / `chunk_fallback_activations` / `generate_chunk(s)` 门面；新增 `facade_chunk_engine_install_switch_and_fallback` 测试。
- `qexed_nbt` 新增 `to_vec_canonical` / `NbtIo::to_writer_canonical`：所有层级 compound key 按字典序输出（`write_compound_content_canonical` 递归），保证同一 NBT 树逐字节确定性（原 `to_vec` 行为不变）；配套单测 `canonical_to_vec_is_byte_deterministic_for_nested_compounds`。

### 21.2 `qexed_world_plugin`

- 内嵌清单 `plugin.toml`：`id = "qexed.world.vanilla"`、`runtime = "static"`、`provides.services = ["qexed:chunk_source"]`、`capabilities.env = ["QEXED_WORLD_DATA", "QEXED_WORLD_SEED", "QEXED_WORLD_PRESET", "QEXED_WORLD_DIMENSION"]`。
- `WorldConfig`：`DEFAULT_SEED = 12345`、`DEFAULT_PRESET = "minecraft:normal"`、`DEFAULT_DIMENSION = "minecraft:overworld"`，默认 `VanillaData::bundled()`（官方 26.4.1 数据包），可由 `QEXED_WORLD_*` 覆盖。
- `VanillaChunkSource`：`OnceLock` 惰性初始化，`Box::leak` 固定 `&'static VanillaData` 供 `Mutex<World<'static>>` 持有；`set_hook` / `clear_hook` 转发 `qexed_world::ChunkGenerationHook`；`generate_chunk` 返回单区块地形 NBT、`generate_chunks` 走完整 3×3 邻域 + 特征装饰流水线；输出均为 26.4.1 命名 NBT（`DataVersion=5141`，`status=minecraft:full`），可用 `decode_chunk_nbt` 解码。
- `VanillaWorldPlugin`：`on_register` 中 `ctx.provide::<dyn ChunkSource>` + `core.install_chunk(&id, source, EngineMode::Compatibility)`（默认主引擎兼回退引擎），`on_cleanup` 调用 `core.remove_plugin(&id)` 回滚。

### 21.3 服务端接入与验证证据

- `qexed_server` 注册内建 `VanillaWorldPlugin::new()`（透传 `QEXED_WORLD_*`），启动 smoke：`discovered=2 enabled=2 failed=0`，惰性初始化不阻塞启动。
- `cargo test -p qexed_world_plugin` 3 passed（`tests/vanilla_world.rs`：经 `PluginManager` 默认原版 NBT 与 `qexed_world` 直接生成逐字节一致、替换优化引擎后禁用回退原版、`ChunkGenerationHook` 生效与清除）。
- `cargo check --workspace --all-targets` = 0；`cargo test --workspace` = 0（123 个测试套件全绿，54 协议无回退）；`cargo build -p qexed_server` = 0；`qexed_bench all --strict` 全 `STRICT_OK`（10k 僵尸 p99 0.3501 ms/tick；100k 活跃 + 1M 空闲熔炉 p99 0.8302 ms/tick；RawId 查表 3.26 ns；空 tick ~0.3 µs）。
- 限制：`ChunkSource` 输出为命名 NBT 字节而非协议编码的区块包；`qexed_world` 的 `generate_chunk`（地形）与 `generate_chunks`（含装饰）语义差异沿袭原 crate；仓库尚无 Play tick/世界循环，区块引擎经 `CoreSdk` 门面与 `PluginManager` 验证。

## 22. Play 阶段：779 原生可玩世界与方块放置/破坏（2026-12-24）

按「推进 Play 阶段，玩家可以放置和破坏方块」实现 M12：新增 `crates/status/qexed_play_world`，由 `CoreSdk` 当前区块引擎（`qexed_world_plugin` 默认原版地形）驱动 26.4.1（协议 779）原生可玩世界；经官方映射 `joined-26.4.1.jar` 的 codec 逐字节核验所有出站帧，并用无头原版 26.4.1 客户端真机实测破坏/放置。

### 22.1 官方注册表与线格式依据

- `DumpPlayData.java`（JDK 25 + 官方映射 `joined-26.4.1.jar`）离线导出 `data/779/{block_states,items,heightmap_types,biomes}.tsv` 并合并压缩为 `registry_779.gz`（raw 3,507,789 B → gz 257,852 B）；`Registry::get()` 惰性解压，全局 ID 与官方一致（如 `minecraft:plains` = 42）。
- `VerifyPlayPacket.java` 用官方 `Clientbound*Packet.STREAM_CODEC` 对 12 类导出帧逐字节解码并校验无尾随字节：`level_chunk_with_light` 19,291 B、`container_set_content` 148 B（36×`64 minecraft:stone`）、`block_update` 9 B、`block_changed_ack` 1 B（sequence=11）、`player_position` 61 B `(8.5,63.0,8.5)`、`set_default_spawn_position`、`player_abilities`、`set_health`、`game_event`、`chunk_batch_start`、`chunk_batch_finished`、`set_held_slot`。
- 关键 779 线格式：`BlockPos` = `(x&0x3FFFFFF)<<38 | (y&0xFFF) | (z&0x3FFFFFF)<<12`；`Direction`（DOWN=0, UP=1, NORTH=2, SOUTH=3, WEST=4, EAST=5）；M12 初版使用 6 个零字节的空光数据，M18 已改为 24 section 全天空光（见 §24.7）。`PalettedContainer` 精确策略（含 M13 真机修复）见 §23.3。

### 22.2 `qexed_play_world` 架构

- `codec.rs`：779 线格式编解码、PalettedContainer、`BlockPos` 打包、`level_chunk_with_light_payload`。
- `nbt_chunk.rs`：解析 `CoreSdk::generate_chunk(x,z)` 返回的 26.4.1 命名 NBT（DataVersion 5141），解码缓存 dense `block_states` / `biomes` / heightmaps；`set_block` 后原地更新并重算高度图。
- `world.rs`：`PlayWorld` 区块缓存、`spawn_frames()` 与 `handle_inbound()` 放置/破坏状态机；处理 `player_action`（START_DESTROY=0 / ABORT=2 / STOP_DESTROY=3）与 `use_item_on`（hand + pos + dir + hit + sequence），写回状态后发送 `block_update` + `block_changed_ack`；`QEXED_PLAY_SPAWN_RADIUS` 控制出生区块半径（默认 0，范围 0..2），`QEXED_PLAY_WORLD_DUMP_DIR` 可导出帧供离线 codec 验证。
- `hooks.rs`：`PlayWorldHooks` 仅对 `protocol == 779` 生效，不触碰 54 协议热路径。

### 22.3 阶段钩子与服务端接线

- `qexed_play::PlayHooks::on_serverbound_reply` 为向后兼容的入站即时回复钩子（默认空），在 `play_loop` 两条分支中于入站帧处理后立即 `send_play_frames` + `flush`；保持同步签名以维持 54 协议时序与确定性，异步工作按 §15.1 模型 A 由宿主在线程池执行。`qexed_plugin::HookRegistry` 转发该钩子；`qexed_play/tests/play_hooks.rs` 增加旧协议零回归断言。
- `qexed_server::ServerHooks` 叠加 `manager.hooks()` 与 `PlayWorldHooks` 后交给 `Door::bind_with_hooks`，未改 `handle_play` 基线。

### 22.4 验证证据

| 检查 | 结果 |
|---|---|
| `cargo test -p qexed_play_world` | 5 单测 + `tests/play_world.rs::vanilla_chunks_support_break_and_place_blocks` 通过（真实原版区块 + 真实 TCP 双工，放置→`block_update(stone)` + `ack(21)`，破坏→`block_update(air)` + `ack(22)`） |
| `cargo test -p qexed_server --test play_break_place` | 1 passed，无头原版 26.4.1 客户端 `play-break-place` 真机进服：`break_state=minecraft:air`、`place_state=Block{minecraft:stone}`、`block_changed_ack` seq=101/102，官方 codec 解码全部通过 |
| `cargo check --workspace --all-targets` | 0 |
| `cargo test --workspace` | 0（127 个测试套件全绿，54 协议零回归；日志 `C:\Users\12198\AppData\Local\Temp\opencode\workspace_test_m12_final.log`） |
| `cargo build -p qexed_server` | 0 |
| `qexed_bench all --strict` | 8 项全 `STRICT_OK`（日志 `C:\Users\12198\AppData\Local\Temp\opencode\bench_m12_final.log`） |

### 22.5 限制与后续

- 仅对协议 779（26.4.1）启用原生 Play 世界；其余 53 个协议沿用原基线行为。
- 仅实现区块流式下发与方块破坏/放置；实体、物品、物理、红石、完整服务端 tick/持久化尚未实现，放置物品固定为 `minecraft:stone`。
- 真机集成测试使用独立随机端口；若 127.0.0.1:25565 被 IDE 端口转发占用，需通过 `QEXED_BIND` 指定空闲端口。

## 23. Play 阶段：走遍地图动态流式加载/卸载与真机调色板修复（2026-12-24）

按「推进走遍地图都能正常加载」实现 M13：以玩家所在区块为中心动态下发/卸载区块，并在真实 26.4.1 PCL 客户端进服崩溃反馈（`IllegalArgumentException: No value with id 135` @ `LevelChunkSection.readBiomes` → `LinearPalette.read`）驱动下修复官方 26.4.1 `PalettedContainer` 线格式，补齐 section 级官方验证。

### 23.1 动态流式加载/卸载

- `codec.rs` 新增 `set_chunk_cache_center_payload`（VarInt x + VarInt z）、`set_chunk_cache_radius_payload`（VarInt radius）、`forget_level_chunk_payload`（i64 BE `ChunkPos.pack()`），并识别入站 `move_player_pos`(30) / `move_player_pos_rot`(31)。
- `world.rs` 以 `center` + `sent` + `view_radius` 维护差量：跨区块时先 `set_chunk_cache_center`，仅下发新进入视距的区块、对离开视距的区块发 `forget_level_chunk`；玩家改动过的 `dirty` 区块保留在缓存中不被卸载驱逐（`MAX_DIRTY_CHUNKS = 512`），回看时直接复用改动。
- 后台工作线程：`spawn_frames()` 仅同步生成 (0,0) 以保证首帧可用，其余视距区块由 `background_worker`（持 `Weak<PlayWorld>`）异步生成，`PlayWorld::poll_ready()` 在 tick 批量下发；`PlayHooks::pending_work()` 在后台有产出/排队时刷新 `last_activity`，避免生成耗时导致空闲超时断开。
- 配置：`QEXED_PLAY_VIEW_RADIUS` 优先于 `QEXED_PLAY_SPAWN_RADIUS`，默认 1，范围 0..3；`with_spawn_radius` 保留为兼容别名；构造器返回 `Arc<Self>`。

### 23.2 官方 section 级验证与真机移动

- `VerifyChunkSection.java`：用官方映射 `LevelChunkSection.read` 逐节解码 `level_chunk_with_light` 的全部 24 个 section（block_states / biomes 调色板 + ID 空间），覆盖 `VerifyPlayPacket.java` 原先只校验包级 `STREAM_CODEC` 的盲区；`VerifyPlayPacket` 目录模式跳过未知命名的辅助帧。
- `HeadlessVanillaClient` 在 `handleLevelChunkWithLight` 中逐节执行官方 `LevelChunkSection.read`，并新增 `play-walk-load` 模式（跨区块移动 → 新区块加载 + 旧区块卸载），Rust 侧 `HeadlessMode::PlayWalkLoad` + `tests/play_break_place.rs` 端到端验证。
- `build.gradle` 对非 26.4.1 版本排除 `VerifyPlayPacket.java` / `VerifyChunkSection.java` / `DumpPlayData.java`；`headless.rs` 仅对 26.4.1 校验 `VerifyChunkSection.java` 时间戳，避免旧版本无谓重编译。

### 23.3 真实客户端崩溃根因与修复（26.4.1 `Strategy`）

通过 `javap -p -c` 核对官方 `Strategy$1`（block states）、`Strategy$3`（biomes）、`SingleValuePalette` / `LinearPalette` / `HashMapPalette` / `GlobalPalette` / `PalettedContainer$Data.write`：

- `bits=0`（`SingleValuePalette`）线格式为 `u8 0 + VarInt global_id`，**没有**调色板长度前缀与 packed longs；原实现多写长度字节，导致后续 section 位流整体错位。
- `Strategy$3`（biomes）对 `ceil_log2(distinct)=1..=8` 全部使用带全局 ID 调色板的 Linear/HashMap（1..=4 Linear，5..=8 HashMap），只有 `>8` 才用 Global（存储位数 `ceil_log2(globalMap.size())=7`）；原实现在 `distinct>3` 时错用 Global 7 位且把调色板索引当作全局 ID 写入，客户端将 packed 数据误读为调色板长度，抛出 `No value with id 135`。
- `Strategy$1`（block states）对 `ceil_log2(distinct)=1..=4` 统一 4 位 Linear，5..=8 为 5..=8 位 HashMap，`>8` 为 Global 16 位；`Global` 模式 packed 条目必须是全局注册表 ID 而非局部索引。
- 修正 `write_paletted_container` / `block_palette_bits` / `biome_palette_bits` / `level_chunk_with_light_payload`，并更新单元测试。

### 23.4 验证证据

| 检查 | 结果 |
|---|---|
| `VerifyPlayPacket` + `VerifyChunkSection`（官方 26.4.1 映射） | `VERIFIED_ALL:57`（包级 codec）、`VERIFIED_ALL_SECTIONS:19`（19 帧 × 24 section 全通过；日志 `verify_codec_after.log`、`verify_sections_after.log`） |
| `cargo test -p qexed_play_world` | 0（单测 + `chunk_streaming` 2 项 + `play_world` 1 项全通过） |
| `cargo test -p qexed_server --test play_break_place` | 1 passed（79.87 s；无头原版客户端逐节解码全部区块 + 破坏/放置 + 跨区块流式加载卸载；日志 `e2e_sections_fix.log`） |
| `cargo check --workspace --all-targets` | 0（`check_m13_final.log`） |
| `cargo test --workspace` | 0（127 套件全绿，54 协议零回归；`workspace_test_m13_final.log`） |
| `cargo build -p qexed_server` / `--release` | 0 / 0 |
| `qexed_bench all --strict` | 8 项全 `STRICT_OK`（`bench_m13_final.log`） |

真机 PCL 客户端验证：release 服务已启动于 `127.0.0.1:25580`（25565 被 IDE 端口转发占用），客户端需连接该端口；上述官方 section 级验证覆盖了真实客户端 `LevelChunkSection.read` 的完整路径。

## 24. 真实原版客户端进程 + Java Agent 钩子（M14，2026-12-24）

### 24.1 目标与定位

`headless_client/` 是「驱动原版网络层的无头测试外壳」，不启动 `net.minecraft.client.main.Main`，因此覆盖不到原版主循环、窗口/资源加载与真实登录链路。M14 新增 `client_agent/`，改为**启动真正的原版客户端进程**，通过 `-javaagent` 注入钩子：

- 拦截 GUI 显示（`Window.show`、`Gui.addInitialScreens` 置空），不显示窗口，保留原版登录、资源加载、渲染与 tick；
- 监听全部入站包（`Client*PacketListener.handle*` 及其客户端实现类）与全部出站包（`Connection.send`）；
- 捕获包处理异常（try/catch 包裹原方法后原样抛出）、`CrashReport.forThrowable` 与未捕获异常；
- 事件以 JSONL 落盘，供 Rust 侧解析与断言。

### 24.2 实现要点

- `client_agent/src/main/java/qexed/agent/ClientAgent.java`：ASM 9.9 `ClassFileTransformer`，`ClassWriter.COMPUTE_FRAMES` 保证 Java 25 栈映射帧合法；把 `asm-9.9.jar` 打包进 agent jar，避免 `-javaagent` 系统类加载器看不到应用 `-cp`。
- `crates/protocol/qexed_protocol_test/src/client_agent.rs`：`build_client_agent` 自动编译打包，`run_real_client_agent` 从 `runtime-libs/26.4.1/*.jar` + `.minecraft/assets` 以 `--quickPlayMultiplayer` 启动真实 `Main`，轮询 JSONL 并汇总 `AgentReport`。
- `guiMode=window` 为默认；`guiMode=screen` 可改为拦截 `Minecraft.setScreen` / `Screen.render` / `GameRenderer.render`。
- 端到端测试 `play_break_place.rs::vanilla_26_4_1_real_main_with_agent_enters_play`（需 `QEXED_REAL_CLIENT_MC_DIR`）：真实主进程完成 Login → Configuration → Play，收到并解码 `ClientboundLevelChunkWithLightPacket`，无 `crash`、`uncaught_exception` 或真实 `packet_error`。

### 24.3 验证证据

- 真实 `Main` + Agent 直连 `127.0.0.1:25580`（官方 26.4.1）：819 条事件，18 个 `ClientboundLevelChunkWithLightPacket`，其中主线程解码 9 个全部成功；零 `No value with id 135`、零崩溃。`running_on_different_thread_exception` 是原版网络线程包排队信号，已在报告中过滤。
- `cargo test -p qexed_server --test play_break_place`（含新 Agent 测试）：2 passed，输出 `real client agent: outcome=chunks_decoded events=209 enter=105 out=30 chunks=2 gui_blocks=2 errors=49 crashes=0 uncaught=0`（`agent_e2e_test3.log`）。

### 24.4 修复「卡在加载地形中」：`LEVEL_CHUNKS_LOAD_START` 事件 ID（2026-12-24）

- 现象：PCL 26.4.1 客户端能连入并解码区块，但界面一直停在「加载地形中」，约 30 秒后提示「连接超时」断开。
- 根因：26.4.1 官方 `ClientboundGameEventPacket$Type.LEVEL_CHUNKS_LOAD_START` 的 ID 是 **13**（原版 `PlayerList` 发送 `LEVEL_CHUNKS_LOAD_START, 0.0F`），客户端 `ClientPacketListener.handleGameEvent` 仅在收到该事件时调用 `LevelLoadTracker.loadingPacketsReceived()`，把状态从 `WaitingForServer` 推进到 `WaitingForPlayerChunk`；`WaitingForServer` 没有 `tick()` 实现，因此永远无法自行放行。服务端 `qexed_play_world::world::spawn_frames()` 原先发的是 `game_event_payload(3, 1.0)`（`CHANGE_GAME_MODE`），导致状态机卡死。
- 修复：`world.rs` 改为 `game_event_payload(13, 0.0)`；Agent 增加 `LevelLoadTracker.loadingPacketsReceived` 与 `ClientPacketListener.notifyPlayerLoaded` 追踪，`AgentReport` 增加 `player_loaded`（以出站 `ServerboundPlayerLoadedPacket` 为准），端到端测试断言 `player_loaded > 0`；`guiMode=none` 可保留真实窗口仅跳过引导屏。
- 验证：`cargo test -p qexed_server --test play_break_place` 2 passed，输出 `real client agent: outcome=player_loaded events=227 enter=105 out=45 chunks=2 loaded=2 gui_blocks=2 errors=49 crashes=0 uncaught=0`（`agent_e2e_terrain_fixed.log`）；`ServerboundPlayerLoadedPacket` 正常发出且无「Timed out while waiting for the client to load chunks」警告，说明是正常进世界而非超时兜底。release 服务已重建并重新监听 `127.0.0.1:25580`。

### 24.5 测试工具加固：真实窗口探针与自动诊断（2026-12-25）


- 问题：M14 的「进服成功」断言只检查区块解码，客户端卡在 `LevelLoadingScreen` 仍报绿；noop `Window.show()` 掩盖了「窗口根本不存在」，且失败时无法区分启动卡死与协议状态机卡死。
- Agent 增强：`ClientAgent.java` 不再默认 noop `Window.show()`（`guiMode=none` 为默认，保留真实窗口与渲染，仅跳过 `Gui.addInitialScreens`），而是在 `Window.show()` 插桩反射读取 SDL `handle` / `width` / `height` / framebuffer 尺寸发出 `window_shown`；noop 抑制路径发 `window_suppressed`；新增 `client_loaded` 事件（`ClientPacketListener.setClientLoaded(boolean)`）与 `packet_enter` 的 `ClientboundGameEventPacket type=<NAME>` 语义字段。
- Rust 报告增强：`AgentReport` 增加 `window_shown` / `window_suppressed` / `window_detail` / `attempts`，`ok` 要求真实窗口有效且 `player_loaded > 0`；`diagnose_events()` 按「窗口 → 启动/资源加载 → 连接/收包 → `LEVEL_CHUNKS_LOAD_START(13)` → `loadingPacketsReceived` → `setClientLoaded(true)` → `ServerboundPlayerLoadedPacket`」顺序给出具体根因；仅对 Windows SDL/Vulkan 建窗偶发的启动阶段卡死自动重试一次。5 个纯函数单元测试覆盖各诊断分支。
- 验证：`cargo test -p qexed_protocol_test --lib client_agent` 5 passed；`cargo test -p qexed_server --test play_break_place` 2 passed，输出 `real client agent: outcome=player_loaded events=224 enter=105 out=40 chunks=2 loaded=2 client_loaded=true level_load_started=1 game_events=["LEVEL_CHUNKS_LOAD_START", "LEVEL_CHUNKS_LOAD_START"] gui_blocks=1 attempts=1 window=1 window_suppressed=0 window_detail="window=com.mojang.blaze3d.platform.Window handle=2149654695696 size=854x480 fb=854x480" errors=49 crashes=0 uncaught=0`（`agent_e2e_window_probe_final.log`）。

### 24.6 Play 阶段 keepalive/ping 与真实客户端自动移动加载区块（2026-12-25）

- 问题：Status 阶段的服务器列表 ping 早已实现，但 Play 阶段服务端此前只在入服基线里发过一次 `minecraft:keep_alive` 全零载荷，既不周期探测存活、也不回写客户端延迟（F3 / Tab 列表无真实 ping）；同时真实客户端进服回归只覆盖「静止进服」，未验证移动时的区块流式加载/卸载。
- 服务端（`qexed_play_world`）：
  - `codec.rs` 按官方映射 `joined-26.4.1.jar` 新增 `keep_alive_payload(id: i64)`（8B 大端）与 `player_info_latency_payload(uuid, username, latency_ms)`：`ClientboundPlayerInfoUpdatePacket` 的 `writeFixedBitSet(8)` 为 **1 字节** `ADD_PLAYER(1)|UPDATE_LISTED(8)|UPDATE_LATENCY(16)=25`，后接 entries 数量、UUID、玩家名、空属性、listed=true 与 VarInt RTT。
  - `hooks.rs` 新增 `KeepAliveState`：40ms/tick 下进服 5s（tick 125）首次、之后每 15s 发一次 `ClientboundKeepAlivePacket`；收到 `ServerboundKeepAlivePacket(id=28)` 后按发送时刻算出真实 RTT，经 `ClientboundPlayerInfoUpdatePacket(id=72)` 回写客户端。仅对协议 779 生效，旧协议零回归。
- 测试工具（`ClientAgent.java` + `client_agent.rs`）：新增 `autoWalk=<步数>` 选项，在 `ServerboundPlayerLoadedPacket` 后经 `Minecraft.execute` 把 `LocalPlayer.setPos(16*step, 64, 0)` 排到主线程，走与真实按键移动完全相同的 `LocalPlayer.tick -> ServerboundMovePlayerPacket` 路径；每步等待新中心区块实际进入 `handleLevelChunkWithLight`（有界 `walkTimeout`）再继续，避免跑过后台地形生成队列。新增 `auto_walk_step` / `auto_walk_chunk` / `auto_walk_done` / `auto_walk_error` 事件与 `AgentReport` 的 `auto_walk_steps` / `auto_walk_done` / `move_player_outs` / `keep_alives_sent` / `keep_alive_acks` / `player_info_updates` 字段。
- 端到端回归：`play_break_place.rs::vanilla_26_4_1_real_main_auto_walk_streams_chunks_and_keepalive` 断言真实窗口、自动移动发包、`SetChunkCacheCenter` / `ForgetLevelChunk` / `LevelChunkWithLight` 流式加载卸载，以及 keepalive 往返与延迟回写；`qexed_play_world/tests/play_world.rs::moving_center_streams_new_chunks_and_unloads_old_ones` 覆盖服务端移动中心异步生成链路。
- 性能观察：默认原版地形单个区块（384 高 + 生物群系）生成约 9–10s（debug/release 相近），因此自动移动按「等新区块到达」推进而非固定短间隔。
- 验证：`cargo test -p qexed_play_world --lib` 8 passed；`cargo test -p qexed_server --test play_break_place` 3 passed（`real client walk agent: outcome=player_loaded events=787 enter=127 out=568 chunks=6 loaded=2 ... auto_walk_steps=2 auto_walk_done=true move_outs=27 keepalives=2 keepalive_acks=2 player_info_updates=4 errors=57 crashes=0 uncaught=0`，`agent_e2e_walk_keepalive_final.log`，`errors` 均为原版 `RunningOnDifferentThreadException`）；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0；`qexed_bench all --strict` 8 项 `STRICT_OK`。

### 24.7 真实客户端区块光数据/流体计数/视距修复与画面证据（2026-12-25）

- 问题：PCL 26.4.1 进服后虽解除「加载地形中」，画面仍以天空与云为主，疑似区块渲染异常。逐字节解码与客户端内探针排除区块载荷/位置包错位，定位到三处与旧版/26.4.1 不一致的实现。
- 修复（`crates/status/qexed_play_world`）：
  - `codec.rs`：`empty_light_data()`（6 字节全零）改为 `static_light_data()`，按旧版 `qexed::world::light::light_for_mode(WorldLightMode::Static)`（sky=15、block=0）与 26.4.1 `ClientboundLightUpdatePacketData` 的 `ByteBufCodecs.BIT_SET` 格式写 4 个 BitSet（skyYMask/emptyBlockYMask = 3B `0xFF,0xFF,0xFF`）、24×2048B 全 0xff 天空光数组与 0 个方块光更新（共 49213B）。全空光数据不会让客户端 `ClientLevel.queueLightUpdate` 填充天空光。
  - `registry.rs` / `nbt_chunk.rs` / `codec.rs`：`LevelChunkSection.fluidCount` 原硬编码 0；新增 `Registry::fluid_states` 与 `is_fluid`（`minecraft:water` / `lava` / `bubble_column` / `kelp` / `kelp_plant` / `seagrass` / `tall_seagrass` 及 `waterlogged=true`），在 `ChunkPacketInput` 传入 `Registry::get()` 按 section 统计真实流体数，对齐旧版 `has_fluid`。
  - `world.rs`：默认视距 `1` → `3`，对齐旧版 `World::default().view_distance = 3`（`QEXED_PLAY_VIEW_RADIUS` / `QEXED_PLAY_SPAWN_RADIUS` 仍可覆盖，范围 0..3）。
- 官方 codec 与客户端证据：
  - `DecodeChunk.java`（`joined-26.4.1.jar`）解码 `level_chunk_with_light_payload` 输出 `DECODE_OK x=0 z=0 remaining=0`，高度图 `[WORLD_SURFACE, MOTION_BLOCKING, MOTION_BLOCKING_NO_LEAVES]`，24 section 全部 `LEFT=0`，光数据 `skyY={0..23} blockY={} emptySkyY={} emptyBlockY={0..23} skyUpdates=24 blockUpdates=0`。
  - 临时诊断 Agent 在客户端主线程读取：`pos=(8.5, 63.0, 8.5) sections=24 sec7Air=false sec7(8,14,8)=Block{minecraft:water}[level=0] sec6(8,15,8)=Block{minecraft:stone} eyePos=(8.5, 64.62000000476837, 8.5) loadedChunks=49`；服务端 `LAND_COLUMNS=0` 证实出生区块 (0,0)（seed 12345）为海洋，故视野以水面、水下地形与天空/云为主。
  - 完整窗口截图（`C:\Users\12198\AppData\Local\Temp\opencode\pcl_25580_dpiaware\dpiaware_small.jpg`）可见水面、水下地形、天空与云、快捷栏及手持方块；此前「只看到天空与云」还叠加了 150% DPI 下截图仅覆盖窗口上半部分与默认视距 1 雾化过近，非区块未解码或位置包错位。
- 验证：`cargo test -p qexed_play_world --lib` 10 passed（新增 `static_light_data_matches_26_4_1_bit_set_and_sky_arrays`、`fluid_state_flags_match_old_servers_has_fluid`）；`cargo test -p qexed_play_world --tests` 2 passed；`cargo test -p qexed_server --test play_break_place` 3 passed；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0；`qexed_bench all --strict` 8 项 `STRICT_OK`（`final_m18.log`）。release 服务重建并监听 `127.0.0.1:25580`。

### 24.8 走图地形消失的真正瓶颈：生物群系 quart 缓存（2026-12-25）

- 现象：M18 修复后静止进服画面正常，但真实客户端「稍微一跑图就不行了」，越过几个区块后地形全部消失、只剩天空与云。用户指出与视野/客户端性能优化或性能有关，按两条链路逐项核对官方 26.4.1 字节码与服务端生成吞吐后确认：**客户端视野优化是放大器，服务端区块生成吞吐不足才是根因**。
- 客户端视野链路（官方 `joined-26.4.1.jar` 字节码）：`ClientPacketListener.handleSetChunkCacheRadius` → `Options.setServerRenderDistance` / `ClientChunkCache.updateViewRadius`（`Storage.inRange` 硬窗口，`replaceWithPacketData` 越界即 `Ignoring chunk since it's not in the view range`）；`LevelExtractor.extract` 使用 `Options.getEffectiveRenderDistance()=min(客户端渲染距离, serverRenderDistance)` 建 `ViewArea`，`SectionOcclusionGraph` 做圆形视距裁剪与视锥/遮挡传播，且仅当 `sectionMesh == UNCOMPILED && SectionUpdateTracker.hasAllNeighbors`（8 个水平邻 section 全部存在）才提交编译；`SkyRenderer` / `CloudRenderer` 独立提取，因此地形 section 缺失时只剩天空与云。
- 实测对比（同一客户端探针沿 +X 以 5 格/秒走 75 格、视距 3）：
  - 修复前：`chunksEntered=2`、`loadedChunks=1→0`、`visibleSections=0`、`renderedSections=0`、`expectedChunks=1`；服务端在 30s 内只发出 1 个新区块，却发了 29 个 `ClientboundSetChunkCacheCenterPacket` 与 13 个 `ClientboundForgetLevelChunkPacket`。中心平移与卸载立即生效，新区块却迟迟不到，`ClientChunkCache` 被掏空，8 邻域门控进一步阻止残留 section 编译。
  - 修复后：`chunksEntered=150`、`loadedChunks=49`（满 7×7）、`expectedChunks=0`、`visibleSections=58`、`renderedSections=40`，完整窗口截图可见水面与左侧 cliff 地形（`pcl_25580_walk_m19c/walk_m19c.png`）。
- 性能根因：release 下 `VanillaChunkSource::generate_chunk` 单块约 **15s**（debug 约 18s）；分阶段剖析显示 `Chunk::compute_biomes` 占 **13.9s（92%）**。它对 384×16×16=98,304 个方块逐一调用 `get_biome_at_block_clamped`，每次都重算 Voronoi 缩放并采样 6 项气候密度函数 + 遍历参数列表；而 26.4.1 群系以 quart（4×4×4 方块）为存储粒度，同一区块最多只有约 (4+1)×(sections*4+2)×(4+1) ≈ 2450 个不同 quart 坐标。
- 修复（`crates/world/qexed_world`）：
  - `generator/biome.rs` 抽出 `BiomeSource::quart_at_block` 复用 Voronoi 缩放逻辑，`get_biome_at_block_clamped` 行为不变。
  - `chunk/mod.rs::compute_biomes` 增加按 `(qx,qy,qz)` 的 quart 缓存，命中直接复用调色板 id，未命中才调用 `get_noise_biome_clamped`，输出与原逐方块路径完全等价。
  - 新增 `tests/biome_cache.rs::cached_quart_biomes_match_per_block_reference`：对区块 (1,0) 全部 98,304 个方块逐一对比原逐方块路径，全部一致。
- 效果：release 单块生成 **15.4s → 0.86s（约 17×）**，5 个区块 NBT 字节长度与优化前逐一相同；超过 5 格/秒走图所需 0.31 区块/秒，服务端流式加载可稳定跟上。注意首屏填满 49 块仍需后台线程约 40s，属渐进加载而非渲染失败。
- 验证：`cargo test --release -p qexed_world --test biome_cache` 1 passed；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0；`qexed_bench all --strict` 8 项 `STRICT_OK`；重建重启 `127.0.0.1:25580` release 服务并做真实客户端走图回归。

### 24.9 区块生成性能对标原版 26.4.1（M20，2026-12-25）

- 目标：默认原版地形 `qexed.world.vanilla` 单在途区块生成吞吐至少达到随仓库打包的 Minecraft 26.4.1 原版同阶段性能，不以降低生成质量、缩视距或热缓存命中冒充提升；保持默认地形输出与 54 协议测试零回退。
- 对照口径：`crates/world/qexed_world/tools/TerrainBench.java`（官方映射 `joined-26.4.1.jar` 编译）与 `examples/terrain_bench.rs` 同为单在途、无跨块缓存、全新坐标；计入口径为群系（6×98×6 quart 气候网格 + Voronoi）、噪声密度、含水层、雕刻、材质规则、高度图，排除结构/FEATURES/光照/存储/网络。参数 `12345 64 256 -8 -1`（16×16 共 256 个区块），每组 `heights=16105` 完全一致。
- 同机三轮交替实测（release，`12345 64 256 -8 -1`，heights 全 16105）：
  - 原版 Java：`mean 35.084–38.171 ms`，`p50 33.459–36.767 ms`，`p95 52.908–57.584 ms`，`26.20–28.50 chunks/s`。
  - Rust `qexed_world`：`mean 16.828–17.599 ms`，`p50 16.041–16.363 ms`，`p95 25.947–30.111 ms`，`56.82–59.42 chunks/s`；均值快约 2.0–2.2 倍（吞吐约 2.0–2.2 倍），p95 约为原版一半。**为 5 格/秒直行、视距 3 所需 7×5/16=2.19 chunks/s 的约 26 倍**。
  - 单块阶段耗时（clean `phase_probe` 临时探针，已移除）：init≈0.07 ms、biome≈1.6–1.8 ms、carve≈0.8 ms、noise≈6.0–6.5 ms、fill≈8.1–8.5 ms、height≈0.8 ms、total≈18.0 ms/块。
- 优化要点（`crates/world/qexed_world`）：
  - `generator/climate.rs`：`ParameterList` 按深度分组构建 BVH，节点用 interval bounds 剪枝，列解析一次搜索；相同 fitness 仍按原下标取最小并保留 interval 边界语义，新增/保留索引与线性扫描对照测试。
  - `chunk/mod.rs` + `generator/biome.rs`：`compute_biomes` 直接构造 6×98×6 quart 网格，`BiomeSource::fill_quarts` 一次批量采样 6 项气候通道并批量解析参数列，`biome_fiddle` 按 quart 角点复用 Voronoi jitter；调色板保持原首用顺序，Voronoi 位序与严格 `<` 比较逐段对齐 `quart_at_block`。
  - `density/sampler.rs` + `density/upscale.rs`：零 Y 缩放噪声按平面广播并验证输入逐列位相等（兼容 Y 依赖数据包）；常量左值二元采样原地复用输出；仅 X/Z 依赖的 spline 按列广播；缓存 cell 复用缓冲；线性 4×8×4 upscaler 增加 `LinearLattice` 顶点缓存与 `linear_columns` 连续列快路径；标量 upscale 用 4³ 栈缓冲替代逐次堆分配。
  - `material/mod.rs` + `chunk/mod.rs`：`CompiledRule` 改为深度优先扁平程序（失败条件跳转整棵子树）；每列复用 `MaterialRuntime`（`surface_depth`/preliminary surface 仅依赖 X/Z，`block_y`/stone_depth/water_height/biome 每个固体 Y 刷新）；用 `block_tags.contains` 取代每块 HashSet 分配，生物群系调色板 clone 移出内循环避免逐块 String 分配。
  - `generator/carver.rs` + `generator/mod.rs`：17×17 来源区块 carver 配置按群系缓存；所有可能群系共享同一 carver 列表时跳过 17×17 气候解析。
  - `chunk/nbt.rs`：方块状态与群系调色板使用稠密槽位映射与直接位打包，去掉逐 section HashMap 构建与二次索引查找。
  - `noise/perlin.rs`：预计算并共享 Perlin 梯度表；普通与 Smeared Perlin 共享 `add_with_y_samples`/`add_column`，梯度/permute 按 Y 样本复用；Y/XZ/XY 缓存改为栈缓冲（长度 >64 才回退堆分配），保持 `wrap`/`floor`/`smoothstep`/`lerp3_f` 算术顺序逐位一致。
  - `density/sampler.rs` + `density/upscale.rs`：`OreVeinDensity` 快路径（先求表达式、后求 a/b 掩码）与 `LinearLattice` 列缓存；新增 4×8×4 单元体积辅助 `linear_484_cell_volume`，`FinalDensityFused`/`NoodleFused` 通过 `write_fused` 直接写出最终密度，省去多张整体积中间缓冲；`OldBlendedNoiseSampler` 复用 scratch 缓冲。
  - `noise/random.rs`：`PositionalRandomFactory::next_float_at` / `at_after_one_float` 快路径，与 `at(x,y,z).next_float()` 位一致。
  - `generator/settings.rs` + `generator/aquifer.rs`：`GlobalFluidPicker`/`FluidPicker` 枚举化去虚化；`is_obviously_air_above` 早退；含水层表面高度/缓存路径与 `compute_substance` 近邻计算精简。
  - `material/mod.rs` + `chunk/mod.rs`：`OreDensity` 枚举去虚化，`apply_ore` 先 roll 再按需求密度（不可通过即早退）；`fill_chunk` 固体块路径内联 biome 单元格索引并通过 `CarvingMask::column_base`/`is_carved_at` 判定雕刻。
- 生成一致性：52 块 canonical NBT SHA-256（3 组参数：`12345 2 32 -8 -1`、`-579 0 12 -321 187`、`12345 0 8 1500 -2300`）与优化前 `4dae2f4e4` 基线逐条相同（最新一轮 52 条哈希对 `m20-original/fingerprints.txt` 零差异，`HASH52_OK diff=0`；此前结果保存为 `m20-current-fp.txt`）；`tests/terrain_performance.rs` 断言 preliminary surface 每列最多采样一次与 3 组 canonical 指纹；`tests/biome_cache.rs` 扩展为 4 组 seed/坐标（含负坐标）98,304 方块逐一对齐原逐方块路径；`generator::climate` 2 项 BVH/边界等价测试通过；全部临时 profiler/探针已从源码移除。
- 真实客户端冷启动连续跑图：全新 release 服务（隔离 `127.0.0.1:25581`、空 root 与 plugins 目录）连接全新 26.4.1 真实 `Main` 客户端（独立 gameDir、仓库外临时探针 Agent，真实 SDL/Vulkan 窗口 + 5 格/秒沿 +X 连续移动 60s 至 x≈305，跨 19 个区块列）。144 次 0.5s 探针结果：首采样 `ms=548 loadedChunks=41 expectedChunks=7 renderedSections=11`（初始加载中）；`ms=1020 loadedChunks=49 expectedChunks=0 renderedSections=30`（视距 3 满载 7×7 区块约 1.0s）。行走期间 `loadedChunks` 有 12 次跨区块边界的瞬时欠载（41–48，立即恢复 49），`expectedChunks` 最大 7（加载初期，稳态为 0），稳态 `renderedSections` 22–62；结束时 `ms=72139 loadedChunks=49 expectedChunks=0 visibleSections=63 renderedSections=46 chunksEntered=364`；无 `crash`/`uncaught_exception`/`diag_error`/`walk_error`，非 `RunningOnDifferentThreadException` 的 `packet_error` 为 0。对比 M19 前修复阶段 `loadedChunks=1→0 renderedSections=0`，冷跑全程地形持续渲染。
- 验证：`cargo check --workspace --all-targets`=0（`m20b_check.log`）、`cargo test --workspace`=0（130 个测试套件、0 failed，含 54 协议回归与 `aquifer_vectors`/`biome_cache`/`terrain_performance`，`m20b_workspace_test.log`）、`qexed_bench all --strict` 8 项 `STRICT_OK`（`m20b_bench.log`）、`terrain_bench`/Java 三轮交替基准与冷跑日志位于 `%TEMP%\opencode\m20_cold2`。



---

## 25. 外部进程插件运行时（`runtime = "process"`，M21，2026-12-25）

为满足「可选插件接入不修改 qexed 本体」且保持 GPL/MIT 边界，本轮新增通用外部进程插件机制：第三方实现可以是任意语言、任意许可证的独立可执行文件，宿主只包含通用协议客户端与加载器，不包含任何具体世界生成源码。

### 25.1 机制

- `qexed_kernel::PluginRuntime` 新增 `Process`（清单 `runtime = "process"`），`PluginManifest::parse_toml` 要求 `entry` 非空（可执行文件路径，相对插件目录或绝对路径）。
- `qexed_plugin::process`：
  - `ProcessLoader`（`PluginLoader`）：扫描 `<plugins_dir>/*/plugin.toml`，仅接管 `runtime = "process"` 的清单；`entry` 相对插件目录解析，缺失平台后缀时自动尝试追加 `.exe`。`StaticLoader` 对 `runtime = "process"` 清单静默跳过，解析错误只由 `ProcessLoader` 报告一次。`PluginManager::new` 默认注册 `ProcessLoader`，服务端无需改动。
  - 帧协议 v1（整数 little-endian）：`u32 body_len` + body（上限 64 MiB）；请求 `u8 version(1) + u32 seq + u8 op + payload`；响应 `u8 version(1) + u32 seq + u8 status + payload`；op：`1` Ping、`2` GenerateChunk（`i64 seed + u16 dim_len + UTF-8 dim + i32 x + i32 z`，成功负载为 26.4.1 命名 NBT）、`3` Shutdown；status：`0` 成功 / `1` 失败（UTF-8 错误信息）。stdin/stdout 只承载协议帧，日志走 stderr；单连接串行并回显 `seq`。
  - `ProcessChunkSource`（`ChunkSource`）：Mutex 串行、子进程惰性启动、异常退出后下次请求自动重启、`shutdown()` 发送 Shutdown 并等待最多 2 秒后强杀。
  - `ProcessChunkPlugin`：`on_register` 先 Ping（失败则不替换主引擎），成功后 `CoreSdk::switch_chunk(&id, source, EngineMode::Optimized)`；`on_cleanup` 调用 `CoreSdk::remove_plugin(&id)` 回退原版并关闭子进程。不调用 `install_chunk`、不重复 `provide::<dyn ChunkSource>()`。
  - 种子/维度取自宿主 `QEXED_WORLD_SEED`（默认 `12345`）与 `QEXED_WORLD_DIMENSION`（默认 `minecraft:overworld`），在每次 GenerateChunk 请求中传给子进程。

### 25.2 与旧桥接方案的关系

- 删除上一版 `crates/plugin/qexed_world_pumpkin_bridge` 以及 `qexed_server` 中的条件注册与依赖；`qexed_server` 恢复为与 `e90e570c2` 一致，默认原版行为零变化。
- `qexed-pumpkin-worldgen`（GPL-3.0-only，独立仓库）只需在自身目录提供 `plugin/plugin.toml` 与二进制；`install.ps1` 将其复制到 `<QEXED_ROOT>/plugins/qexed-pumpkin-worldgen/`，启动 `qexed_server` 即自动启用，无需环境变量。

### 25.3 安全与限制

- 外部进程为受信任插件（与 T0 同级信任假设），崩溃/超时不拖垮宿主；单请求串行，当前仅支持区块源能力，后续能力需扩展协议版本。
- 进程插件无法绕过内核清单校验与依赖拓扑（如 `qexed.world.vanilla`）；禁用/清理会回滚引擎并回收子进程。
- 验证：`qexed_kernel`/`qexed_plugin`/`qexed_world_plugin` 测试全通过（含真实外部二进制经插件目录切换与回退）；`cargo check --workspace --all-targets`=0；`cargo test --workspace`=0（131 套件 0 failed）；进程插件模式下真实 26.4.1 无头客户端 `play_break_place` 1 passed（18.94s）；`install.ps1` + `qexed_server` smoke `discovered=3 enabled=3 failed=0`、listening、无残留进程。

---

## 26. Play 基础玩法补齐（M22，2026-12-25）

对照旧版 v4（协议 775/26.1.2）补齐 r1（协议 779/26.4.1）缺失的 Play 基础玩法，落在 `crates/status/qexed_play_world`，默认原版行为与现有测试零回归。

### 26.1 多玩家会话与网络入口

- `PlayWorld` 由单玩家改为按 UUID 保存的 `PlayerSession`（center/sent/背包 36 格含 hotbar 0..8/选中槽/游戏模式/生命/饥饿/饱和/经验/位置/挖掘状态）；旧无 profile API 作为 nil UUID 默认玩家的包装，现有 `tests/play_world.rs` 与 `tests/chunk_streaming.rs` 全部经 nil UUID 走通。
- 新接口 `spawn_frames_for`/`poll_ready_for`/`handle_inbound_for`/`on_tick_for`/`update_center_for`/`on_exit`/`with_save_dir`；后台区块生成队列改为 `(Uuid, coord)` 按玩家入队/下发，多玩家互不消费对方的 ready 帧。
- `PlayHooks` 增加默认空实现 `on_play_exit_profile(&self, protocol, profile)`，在 `qexed_play::handle_play_with_hooks` 的 exit 点先于 `on_play_exit` 调用；`HookRegistry`、`ServerHooks`、`PlayWorldHooks` 逐层转发到 `world.on_exit(&profile.uuid)`。
- 默认游戏模式仍为创造（与 `minimal_login_payload` gameType=1 一致），创造模式下 `player_action` 0/3 立即破坏方块，保证既有 `play_world.rs`/`chunk_streaming.rs`/真实客户端 `play_break_place` 零回归；`/gamemode survival` 后才进入计时挖掘、掉落与生存逻辑。

### 26.2 线格式（779 / 26.4.1）

- 出站：`system_chat`、`container_set_content`（46 槽，空槽前缀 `00002e`）、`container_set_slot`（containerId VarInt + stateId VarInt + slot i16 BE + ItemStack OPTIONAL）、`set_cursor_item`、`set_experience`（f32 progress + VarInt level + VarInt total）、`set_time`（i64 gameTime + VarInt clockUpdates count + clock id VarInt + `ClockNetworkState`：VarLong totalTicks + f32 partialTick + f32 rate）、`respawn`、`player_combat_kill`、`set_health`（伤害/饥饿/自然回复）、`player_abilities`、`game_event`（3 切换游戏模式 / 13 升级提示）、`set_held_slot`（保持为入服帧最后一帧）。
- 入站映射：`change_game_mode=5, chat_ack=6, chat_command=7, chat_command_signed=8, chat=9, client_command=12, container_click=18, keep_alive=28, move_pos=30, move_pos_rot=31, move_rot=32, move_status=33, player_action=41, set_carried_item=54, set_creative_mode_slot=57, use_item_on=66, use_item=67`。
- 官方 codec 校验：`crates/protocol/qexed_protocol_test/headless_client/src/main/java/qexed/headless/VerifyPlayPacket.java` 扩展覆盖 `container_set_slot`/`set_cursor_item`/`set_experience`/`system_chat`/`player_combat_kill`/`set_health`/`set_held_slot` 等 41 帧全部 `VERIFIED_ALL:41`；`set_time` 因 `ClientboundSetTimePacket.STREAM_CODEC` 需 `world_clock` 注册表无法在无注册表环境解码，改用官方探针基准样本 `00000000000003e80100e8073e8000003f800000` 校准并由单测逐字节锁定。

### 26.3 聊天、命令、背包与挖掘

- 聊天：`system_chat` 回显给发送者并把 `<name> text` 放入其他玩家广播队列，`on_tick_for` 下发；发送者不重复接收。
- 命令（去 `/`、大小写不敏感、回复走 `system_chat`）：`/help`、`/list`、`/version`、`/plugins`、`/seed`、`/spawn`、`/gamemode|/gm`、`/tp|/teleport`、`/give`（可选玩家名）、`/time`、`/kill`、`/clear`、`/xp|/experience`。
- 背包：36 格内部索引 ↔ 46 槽 `InventoryMenu` 映射（hotbar 0..8 ↔ 菜单 36..44，main 9..35 ↔ 9..35）；`set_carried_item`、`set_creative_mode_slot`（仅创造模式生效）、`container_click` 支持 pickup/quick_move/swap/clone/throw 并同步 cursor；`player_action` 4/5 丢弃。
- 挖掘：创造模式即时破坏；生存模式 `PendingDig` 按硬度计时（提前释放仅 ACK 不破坏），START 持久化、ABORT 取消、超时后 STOP 或 tick 路径完成破坏并掉落物品进背包（泥土 0.5s），`use_item_on` 按选中槽放置并在生存模式消耗。

### 26.4 生存、死亡、重生、经验与时间

- `SurvivalState`：生命/饥饿/饱和/自然回复/星饿/摔落伤害（落差 −3，按 `set_health` 下发）/虚空伤害（y < −64）。
- 死亡后 `player_combat_kill`（字面量 `"<name> died"`），`client_command(0)` 重生发送 `respawn` + 入服帧子集并满血回到出生点。
- `/xp add` 与经验表按 `7` 起点累计升级（10 → 等级 1，剩余 3；16 → 等级 2），`set_experience` 同步。
- `set_time` 同步 worldTime 与 overworld clock，`on_tick_for` 每 25 tick（20 t/s）推进 20 tick。

### 26.5 持久化

- 仅在显式提供存档目录时启用：`PlayWorld::with_save_dir(core, radius, Option<PathBuf>)`；`qexed_server` 规则为 `QEXED_PLAY_SAVE_DIR` → `QEXED_SAVE_DIR` → 显式 `QEXED_ROOT/world`，否则纯内存（`with_view_radius` 恒为 `None`），避免 `play_break_place`/`chunk_streaming` 污染工作目录。
- 玩家数据：`qexed_nbt` 命名 NBT 写 `<save>/playerdata/<uuid>.dat`；`on_play_enter` 恢复位置/模式/背包/经验/生命等，tick 周期保存，`on_play_exit_profile` 退出保存；读档重置 `dead=false`/`death_notified=false`。
- 区块：`ChunkData::to_nbt(registry)`/`to_nbt_bytes` 产出 26.4.1 命名 NBT（DataVersion=5141、xPos/zPos/yPos、status="minecraft:full"、sections（Y/block_states(palette+data)/biomes(palette+data)）、Heightmaps WORLD_SURFACE/MOTION_BLOCKING/MOTION_BLOCKING_NO_LEAVES；palette 名带 `[k=v,...]` 时拆出 Properties；单元素调色板不写 data）；脏区块经 `qexed_world::region::{region_path,write_chunk}` 写回 `<save>/region/r.x.z.mca`，`chunk()` 在内存缺失时先 `read_chunk` 再回退 `core.generate_chunk`。
- 修复 `qexed_world::region`：旧实现把位置、扇区数与时间戳表索引写错（`data[i]`/`data[HEADER+i]`/`data[SECTOR+i]`），导致区块头部损坏；现按 Anvil 规范读取 4B 位置项（3B 扇区号 + 1B 扇区数）、2 KiB 头、时间戳表 4B 对齐，并新增 `region_roundtrip_returns_original_nbt_bytes` 单测覆盖同区域多区块与覆盖写。

### 26.6 已知简化

- 仅 `GameMode::Survival` 放置消耗物品；`player_action` 4/5 丢弃不回 `block_changed_ack`；死亡消息为字面量；放置仅允许空气目标；仅 `/kill` 或坠落/虚空伤害触发死亡。
- 未实现合成、熔炉、红石、实体/怪物、WASM 插件与多世界维度切换（留待后续里程碑）。

### 26.7 验证

- `cargo test -p qexed_play_world`：lib 20 单测、`chunk_streaming` 2 passed、`play_world` 2 passed、`m22_gameplay` 3 passed（聊天/命令/背包/创造槽位、生存计时挖掘与掉落/摔倒伤害/死亡重生、玩家数据与 `.mca` 持久化及真实原版区块 NBT 往返）。
- `cargo test -p qexed_world --lib region_roundtrip` 1 passed。
- `cargo check --workspace --all-targets` 无 error；`cargo test --workspace` 132 个 `test result: ok`、0 failed（含进程插件二进制环境、`play_break_place` 3 passed、`qexed_server` 启动、54 协议回归；日志 `%TEMP%\opencode\qexed_test_workspace.log`）。
- `VerifyPlayPacket` 对 `QEXED_PLAY_WORLD_DUMP_DIR` 导出的 M22 帧逐一解码：`VERIFIED_ALL:41`（含 `system_chat` 文本内容、`set_cursor_item` 0/12 diamond、`set_experience`、`set_health` 等）。
- `qexed_bench all --strict`（release）8 项全 `STRICT_OK`（日志 `%TEMP%\opencode\bench_m22_final.log`）。

## 27. 插件与内核层多世界（M23，2026-12-25）

在插件与内核层支持多维度/多世界，并允许插件定义「全区块操作同步」的自定义世界。Play 层（登录维度、`respawn`、存档目录与玩家维度字段）仍保持主世界单世界模型，留待后续里程碑。

### 27.1 内核多世界契约（`qexed_kernel`）

- 新增 `world` 模块：
  - `WorldDescriptor { dimension, preset, min_y, height, sea_level, custom, chunk_mode }`，构造器 `vanilla(dimension, preset, min_y, height, sea_level)` 与 `custom(dimension, preset)`（默认 -64..320、海平面 63、同步模式），builder `with_bounds` / `with_chunk_mode`，`is_synchronous()`。
  - `WorldChunkMode::{Synchronous, Asynchronous}`：`Synchronous` 表示生成/读取/保存/卸载在调用返回前完成，无后台队列。
  - `WorldSource: Send + Sync`：插件自定义世界的同步区块操作契约 —— `generate_chunk(dimension, x, z)`、`generate_chunks(dimension, targets)`（默认逐块）、`load_chunk`（默认 `Ok(None)`）、`save_chunk`/`unload_chunk`（默认空操作）。
- `ChunkSource` 保持旧方法不变，新增带默认实现的方法（所有旧引擎零改动可用）：
  - `generate_chunk_in(dimension, x, z)` / `generate_chunks_in(dimension, targets)` 默认转发到旧方法；
  - `worlds() -> Vec<WorldDescriptor>` 默认空；`supports_dimension(dimension)` 默认按 `worlds()` 判断，未声明世界时接受任意维度。

### 27.2 Core SDK 多世界路由与自定义世界（`qexed_sdk_core`）

- `EngineHub`/`CoreSdk` 新增：
  - `register_world(&PluginId, WorldDescriptor, Arc<dyn WorldSource>) -> Result<(), CoreError>`：校验维度非空、不重复、且描述符必须为 `Synchronous`（否则 `CoreError::InvalidWorld`）；记录归属插件，`remove_plugin` 自动注销，`clear_runtime` 清空。
  - `unregister_world(dimension) -> bool`、`registered_worlds()`、`world_source(dimension)`。
  - `worlds()`：已注册自定义世界优先，其后为当前区块引擎声明的世界（按维度去重）；当前引擎未声明世界时补充回退引擎声明（例如进程插件回退到原版三维度）。
  - `world(dimension)`、`supports_dimension(dimension)`。
  - `generate_chunk_in` / `generate_chunks_in`：自定义世界源优先，否则路由到当前区块引擎的维度感知方法。
  - `load_chunk` / `save_chunk` / `unload_chunk`：同步调用自定义世界源；无自定义世界源时返回错误（引擎提供的维度不隐式落盘）。
- 自定义同步世界示例：

```rust
struct ArenaWorld;
impl WorldSource for ArenaWorld {
    fn generate_chunk(&self, dimension: &str, x: i32, z: i32) -> Result<Vec<u8>, String> {
        Ok(vec![/* 26.4.1 命名 NBT 区块载荷 */])
    }
}

let core = ctx.require::<CoreSdk>()?;
core.register_world(
    ctx.id(),
    WorldDescriptor::custom("acme:arena", "acme:arena").with_bounds(0, 256, 64),
    Arc::new(ArenaWorld),
)?;
// 其他插件随后可调用：
// core.generate_chunk_in("acme:arena", x, z)
// core.generate_chunks_in("acme:arena", &[(x, z), ...])
// core.save_chunk("acme:arena", x, z, &nbt) / core.load_chunk(...) / core.unload_chunk(...)
```

### 27.3 原版与外部进程插件多维度

- `VanillaChunkSource`：`VanillaState` 持有共享 `VanillaData`、解析后的 `ParsedDensityFunctions` 与 `Mutex<HashMap<String, World<'static>>>`；`generate_chunk_in` 按请求维度惰性创建并缓存 `World`（短名自动补 `minecraft:` 前缀），`generate_chunk`/`generate_chunks` 使用 `WorldConfig.dimension` 默认维度保持不变；`worlds()` 声明 `minecraft:overworld`（-64/384/63）、`minecraft:the_nether`（0/256/32）、`minecraft:the_end`（0/256/0）；`supports_dimension` 按规范化维度匹配。
- `ProcessChunkSource`：`GenerateChunk` 帧原本就携带 `u16 dim_len + UTF-8 dimension`；`generate_chunk_in` 现按调用方请求维度编码请求，旧 `generate_chunk` 仍使用 `QEXED_WORLD_DIMENSION`（默认主世界）；协议版本与帧格式不变，无需重建旧插件。`ProcessChunkSource::worlds()` 保持默认空（通用协议不声明能力，按任意维度透传，由外部进程校验）；`CoreSdk::worlds()` 因此回退显示原版三维度描述。

### 27.4 已知限制与后续

- Play 层仍硬编码主世界：`minimal_login_payload`（`dimensionType=0`/`minecraft:overworld`）、`codec::respawn_payload`（overworld/seaLevel 63）、`set_time` 固定 overworld clock、`PlayWorld` 区块键 `(cx, cz)` 无维度、存档 `<save>/region` 单目录、玩家 NBT 无 `Dimension` 字段；需要 PlayWorld 维度键、`respawn` 参数化、存档 `dimensions/<ns>/<path>/region` 布局与维度切换命令后才能端到端多世界玩法。
- 下界生成仍有约 0.92% 方块差异（表面/特征装饰），末地完全一致；`the_nether`/`the_end` parity 尚未纳入自动测试。
- 插件自定义世界目前只在插件/内核层可调用；将自定义世界/多维度接入 Play 会话与网络出生/切维度流程留待后续。

### 27.5 验证

- `cargo test -p qexed_kernel`：20 passed（含 `engine::tests::chunk_source_dimension_defaults_and_multi_world_override`、`world::tests::descriptor_constructors_and_builders`）。
- `cargo test -p qexed_sdk_core`：11 单测 + `core_sdk` 4 passed（含 `facade_multi_world_routing_and_custom_world_rollback`：多维度路由、自定义同步世界生成/批量/保存/读取/卸载、重复/异步/空维度拒绝、插件清理与 `clear_runtime`）。
- `cargo test -p qexed_world_plugin`（带 `QEXED_TEST_PROCESS_CHUNK_BIN` 真实 release 二进制）：5 passed，其中 `vanilla_chunk_source_generates_all_three_vanilla_dimensions` 校验下界/末地结果与直接 `World` 生成逐字节一致；进程插件测试校验 `generate_chunk_in("minecraft:the_nether", 0, 0)` 返回非主世界且非空气的下界区块，`core.worlds()` 回退包含三维度。
- `cargo check --workspace --all-targets` 无 error；`cargo test --workspace` 132 个 `test result: ok`、0 failed（日志 `%TEMP%\opencode\qexed_test_workspace_m23.log`）。
- `qexed_bench all --strict`（release）8 项全 `STRICT_OK`（日志 `%TEMP%\opencode\bench_m23.log`）。
- 代码提交 `e7b4eee97` 已推送 `origin/r1`。

## 28. 创建主动请求：临时世界与自定义世界生命周期（M24，2026-12-25）

在 M23 多世界契约之上补齐「创建临时世界等主动请求」，让插件在本 Layer 内自行创建/销毁/重置世界；仍不涉及 Play 层会话。

### 28.1 世界描述与请求（`qexed_kernel`）

- `WorldPersistence::{Persistent, Temporary}`：`Temporary` 表示仅驻留宿主内存，删除/卸载即丢弃，不保留宿主侧数据。
- `WorldDescriptor` 新增 `persistence` 字段，新增构造器 `WorldDescriptor::temporary(dimension, preset)`（`custom = true`、默认 -64..320、海平面 63、同步区块模式、`Temporary`），builder `with_persistence(...)` 与查询 `is_temporary()`；`vanilla`/`custom` 默认 `Persistent`。
- 新增 `WorldCreateRequest { descriptor, source: Option<Arc<dyn WorldSource>>, generator_dimension: Option<String> }`：
  - `WorldCreateRequest::custom(descriptor, source)`：持久自定义世界，必须提供同步 `WorldSource`；
  - `WorldCreateRequest::temporary(descriptor)`：临时世界，`source` 可为空 —— 生成走当前区块引擎（`generator_dimension`，缺省为世界自身维度），`save_chunk` 写入宿主内存，`unload_chunk`/`delete_world`/插件清理丢弃；
  - builder `generated_from(dimension)` / `with_source(source)`。

### 28.2 EngineHub / CoreSdk

- `EngineHub::create_world(plugin, request) -> Result<WorldDescriptor, CoreError>`：校验维度非空、未重复、描述符 `Synchronous`；`Persistent` 无 `source` 返回 `CoreError::InvalidWorld`；`Temporary` 自动附带宿主内存区块存储 `Mutex<HashMap<(i32, i32), Vec<u8>>>`。
- `CoreSdk` 新增：`create_world`、`create_temporary_world`（要求描述符为 `Temporary`）、`delete_world`（注销自定义或临时世界，临时内存区块随注册丢弃）、`reset_temporary_world(dimension)`（清空该临时世界全部内存区块并返回数量；非临时或未注册报错）。
- 路由：`generate_chunk_in`/`generate_chunks_in` 对临时世界无 `source` 时委托当前区块引擎按 `generator_dimension` 生成；`load_chunk` 先读宿主内存再询问自定义源；`save_chunk` 对临时世界只写宿主内存（不落源）；`unload_chunk` 丢弃内存副本并通知自定义源；`supports_dimension` 覆盖已注册临时世界。
- 生命周期：`remove_plugin` 计入并移除归属插件的全部自定义/临时世界，`clear_runtime` 清空；`unregister_world`/`delete_world` 删除后维度回落到区块引擎（若无该维度由引擎报错）。

### 28.3 示例

```rust
// 临时副本世界：地形复用原版主世界生成，编辑只进宿主内存，赛后删除。
let desc = WorldDescriptor::temporary("acme:arena", "minecraft:normal").with_bounds(0, 256, 64);
core.create_temporary_world(ctx.id(), desc)?;
let layout = core.generate_chunk_in("acme:arena", 0, 0)?;      // 走区块引擎 overworld（或 generated_from 指定）
core.save_chunk("acme:arena", 0, 0, &edited_nbt)?;              // 仅宿主内存
let reloaded = core.load_chunk("acme:arena", 0, 0)?;            // Some(edited_nbt)
core.reset_temporary_world("acme:arena")?;                       // 清空内存区块（重开一局）
core.delete_world("acme:arena");                                 // 注销并丢弃
```

### 28.4 验证

- `cargo test -p qexed_kernel`：21 passed（含 `world::tests::create_request_constructors_and_builders` 与 `descriptor_constructors_and_builders` 临时/持久断言）。
- `cargo test -p qexed_sdk_core`：11 单测 + `core_sdk` 5 passed（`facade_temporary_world_lifecycle_and_host_memory_storage`：无源临时世界走引擎生成 + 内存保存/读取/重置、基于自定义源的临时世界 `save` 不落源且 `unload` 通知源、`create_temporary_world` 便捷入口、持久缺源/异步/重复/非临时入口校验、插件移除清理）。
- `cargo check --workspace --all-targets` 无 error；`cargo test --workspace`（带 `QEXED_TEST_PROCESS_CHUNK_BIN`）132 套件 0 failed（日志 `%TEMP%\opencode\qexed_test_workspace_m24.log`）。
- `qexed_bench all --strict`（release）8 项全 `STRICT_OK`（日志 `%TEMP%\opencode\bench_m24.log`）。
- 代码提交 `7c95c2001` 已推送 `origin/r1`。

## 29. 插件调用：进程协议扩展与远程服务互调（M25，2026-12-25）

围绕「一切皆插件」下的性能与插件调用问题，先补齐进程插件通用调用协议与调用路径基准，并给远程服务划定冷路径边界。

### 29.1 远程服务互调（`qexed_sdk_core::remote`）

- `RemoteService: Send + Sync`：`call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String>`、`notify(&self, event, payload)`（默认返回不支持）、`methods() -> Vec<String>`（默认空）。
- `CoreSdk` 新增（Cold path，按名称/方法字符串路由；禁止用于逐实体/逐方块热路径）：
  - `register_remote_service(plugin, name, Arc<dyn RemoteService>) -> Result<(), CoreError>`：拒绝空名/重复名（`CoreError::InvalidRemoteService`），记录归属插件；
  - `unregister_remote_service(name) -> bool`、`registered_remote_services()`、`remote_service(name)`、`remote_methods(name)`；
  - `call_remote(name, method, payload)`、`notify_remote(name, event, payload)`；
  - `remove_plugin` 移除归属远程服务并计入数量；`clear_runtime` 清空。
- 边界纪律：热路径（逐实体/方块/tick）只用 T0/T1 进程内批量 ABI 与 `RawId` 稠密表；远程服务只承载进程插件、存档/查询、批处理粗粒度请求。

### 29.2 进程协议扩展（`qexed_plugin::process`，向后兼容）

- 帧格式与 `version = 1` 不变，新增可选 op：
  - `4 Describe`：空负载；成功负载 `u16 count + (u16 len + UTF-8 method)*`，`decode_method_list` 校验；
  - `5 Call`：`u16 method_len + UTF-8 method + payload`；成功响应负载为原始字节，失败为 UTF-8 错误；
  - `6 Notify`：`u16 event_len + UTF-8 event + payload`；成功响应负载为空。
- 旧 v1 进程插件（如 `qexed-pumpkin-worldgen`）对未知 op 返回 `status = 1`，宿主将其视为不支持扩展，Ping/GenerateChunk/Shutdown 行为不变、无需重建二进制。
- 新增编码器 `encode_describe_request` / `encode_call_request` / `encode_notify_request` / `encode_process_response`。
- `ProcessChunkSource`：新增 `describe()`（方法列表缓存，进程重启后失效）、`call(method, payload)`、`notify(event, payload)`；实现 `RemoteService`。`ProcessChunkPlugin::on_register` 以插件 id 为名称注册远程服务，cleanup 经 `remove_plugin` 注销并关闭子进程。
- 限制：协议仍为单连接串行请求/响应，未实现超时/取消、并发流水线与插件主动推送（plugin→host 帧）；这些与 Play 实时会话接入留待后续。

### 29.3 调用路由与性能门禁

- 优化 `CoreSdk::generate_chunk_in` / `generate_chunks_in`：单次 `EngineHub` 读锁内完成世界查找与当前引擎句柄克隆，减少一次锁获取。
- `qexed_bench` 新增 `plugin-call` 场景（`--strict`，600 样本 × 1000 次调用）：
  - `plugin-call`（缓存 `Arc<dyn ChunkSource>` 直接调用）：约 3.1 ns/call；
  - `plugin-call-sdk`（经 `CoreSdk::generate_chunk_in` 路由）：约 40.8 ns/call；
  - `plugin-call-require`（每次 `ServiceRegistry::require::<dyn ChunkSource>` 后调用）：约 52.7 ns/call；
  - 门禁：每项 p99 ≤ 1 µs/call（`STRICT_OK`）。结论：启用期缓存 `Arc` 后插件调用开销在纳秒级；禁止在 tick 内反复 `require`（仍有约 50 ns + 哈希/锁开销）。

### 29.4 验证

- `cargo test -p qexed_plugin`：unit 3 + `process_call` 4（fixture 真实子进程：describe 缓存/echo/upper/fail/notify_count、generate_chunk_in 带维度、经 `PluginManager` 注册 `acme.process` 并经 `CoreSdk::call_remote`/`notify_remote`、shutdown 清理、未知方法后连接仍可用）全部通过；另有既有 hooks/manager/process_plugin 套件全绿。
- `cargo test -p qexed_sdk_core`：11 单测 + `core_sdk` 6 passed（`facade_remote_service_routing_and_cleanup`：注册/路由/notify/空名重复拒绝/按插件清理/clear_runtime）。
- `cargo test -p qexed_world_plugin`（带 `QEXED_TEST_PROCESS_CHUNK_BIN` 真实 v1 外部进程）：5 passed，确认旧插件无需修改。
- `cargo check --workspace --all-targets` 无 error；`cargo test --workspace`（带进程插件二进制）133 套件 0 failed（`%TEMP%\opencode\qexed_test_workspace_m25.log`）；`qexed_bench all --strict` 11 项全 `STRICT_OK`（`%TEMP%\opencode\bench_m25.log`）。
- 代码提交 `b1478dbc1` 已推送 `origin/r1`。

## 30. 实时 tick 驱动与进程插件推送/超时（M26，2026-12-25）

把插件系统接入服务端真实时钟：全局 20 TPS 循环运行 `Scheduler` 阶段系统并发布冷事件 `TickEvent`；同时补齐进程插件的主动推送与请求超时。

### 30.1 实时 tick（`qexed_kernel` / `qexed_plugin` / `qexed_server`）

- 新增 `qexed_kernel::events::TickEvent { tick: u64 }`（冷事件，每个全局 tick 在全部阶段系统执行完毕后发布；`tick` 与 `SystemContext::tick` 一致，从 0 递增）。
- `KernelShared::run_live_tick() -> TickReport`：获取调度器锁执行 `run_tick(SystemContext::new(tick))`，释放锁后发布 `TickEvent`；`KernelShared::scheduler_tick()` 查询已完成 tick 数。
- `PluginManager::run_tick()` / `PluginManager::tick()` 委托内核；插件在 `on_register` 中用 `ctx.register_system_fn` 注册阶段系统、`ctx.subscribe_cold::<TickEvent, _>` 订阅每 tick 观测事件，禁用/卸载时自动回滚。
- `qexed_server` 启动全局 tick 任务：`QEXED_TICK_INTERVAL_MS`（默认 `50`，20 TPS；`<= 0` 关闭）按固定间隔调用 `shared.run_live_tick()`，`MissedTickBehavior::Skip`，退出前 abort；与各连接的 Play tick 循环解耦，多连接不会重复驱动同一系统。
- 示例插件 `qexed.example` 订阅 `TickEvent` 并把 `server_ticks` 写入 Status JSON（`qexed_example.server_ticks`），作为真实服务端 tick 推进的可观测证据。
- 边界说明：热路径行为槽/热事件/红石/熔炉仍由插件系统在自己的阶段内以批量切片调用（`CoreSdk::flat_behaviors`、`tick_furnaces`、红石引擎等），服务端每个 tick 驱动这些系统一次；仓库尚无实体/红石世界模拟，PlayWorld 负责方块/背包/流式加载并继续按连接 40ms tick。

### 30.2 进程插件主动推送与请求超时（`qexed_plugin::process`，协议 v1 兼容）

- 主动推送帧（plugin → host，任意时刻，与响应帧同构）：`version=1` + `seq=0` + `status=255`（`STATUS_PUSH`）+ `u16 event_len + UTF-8 event + payload`；`encode_push_event` / `decode_push_event` 校验版本与状态码。
- 进程客户端改为独立读线程 + 通道：`ProcessHandle` 读线程持续读帧送入 `mpsc`，`ProcessChunkSource::send` 在等待目标 `seq` 响应期间遇到推送帧先收集，释放状态锁后通过 `set_event_handler` 回调分发（回调在调用方线程执行，不得回调同一来源）；`clear_event_handler` 可清除。
- `ProcessChunkPlugin::on_register` 自动设置事件处理器，把推送事件包装为 `ProcessPluginEvent { plugin, event, payload }`（实现 `Event`）发布到内核冷事件总线，其他插件可 `ctx.subscribe_cold::<ProcessPluginEvent, _>` 订阅。
- 请求超时：默认 `DEFAULT_TIMEOUT_MS = 30_000`，`ProcessChunkSource::with_timeout(Duration)` 或环境变量 `QEXED_PROCESS_TIMEOUT_MS`（`ProcessLoader` 读取）覆盖；等待响应超时/子进程退出/帧错误时杀掉子进程、清空 `methods` 缓存并返回错误；沿用既有重试语义（非刚启动的进程先自动重启重试一次），下次调用自动重新拉起。
- 仍为单连接串行请求（同一时刻单在途），不支持并发流水线/取消；旧 v1 插件不发送 `status=255`，行为不变。

### 30.3 验证

- `cargo test -p qexed_kernel`：22 passed（`live_tick_runs_systems_then_publishes_tick_event`：系统 tick 0/1 + `TickEvent` + `scheduler_tick`）。
- `cargo test -p qexed_plugin`：unit 3 + `live_tick` 1 + `process_call` 6 + 既有 hooks/manager/process_plugin 全绿；`process_call` 覆盖推送帧编解码/等待响应期间分发/清除处理器、超时杀进程与自动重启（耗时受控、PID 变化、方法缓存重建）、经 `PluginManager` 转发 `ProcessPluginEvent` 到内核总线。
- `cargo test -p qexed_plugin_example`：2 passed（`manager.run_tick()` 驱动 `server_ticks` 计数与 Status JSON；卸载后 tick 不再回调）。
- `cargo test -p qexed_server --test live_tick`：2 passed（真实 `qexed_server` 子进程 `QEXED_TICK_INTERVAL_MS=20` 下 Status `server_ticks` 随时间增长；`=0` 保持 0）。
- `cargo test -p qexed_world_plugin`（带真实 v1 外部进程）：5 passed；`cargo test -p qexed_plugin_example` 2 passed；`cargo test -p qexed_sdk_core` 11+6 passed。
- `cargo check --workspace --all-targets` 无 error；`cargo test --workspace`（带进程插件二进制）135 套件 0 failed（`%TEMP%\opencode\qexed_test_workspace_m26.log`）；`qexed_bench all --strict` 11 项 `STRICT_OK`（`%TEMP%\opencode\bench_m26.log`）。

## 31. Play 层多世界（M27，2026-12-25）

让 `qexed_play_world` 从单主世界扩展为按玩家保存维度的多世界：区块缓存/后台流式加载/存档目录/广播均按维度隔离，切换维度通过 `respawn` 下发并重新流式加载新维度区块。

### 31.1 维度模型（`qexed_play_world`）

- 新增 `dimension` 模块：常量 `OVERWORLD`/`THE_NETHER`/`THE_END`；`normalize` 支持别名（`overworld`/`nether`/`end` 及 `minecraft:` 前缀）与 `ns:path` 自定义维度；`type_id` 映射 26.4.1 维度类型注册表 ID（overworld=0、the_nether=1、the_end=2，自定义回退 0）；`region_dir` 采用原版目录布局：主世界 `<save>/region`、下界 `<save>/DIM-1/region`、末地 `<save>/DIM1/region`、自定义 `<save>/dimensions/<ns>/<path>/region`（过滤 `.`/`..` 防路径穿越）。
- `PlayerSession` 新增 `dimension`（默认 `minecraft:overworld`）；玩家 NBT 写入/读取 `Dimension` 字符串，旧存档缺字段保持主世界零回退。
- `PlayWorld`：
  - 区块缓存改为按维度嵌套（`dimension -> (cx,cz) -> ChunkData`），后台队列与就绪列表携带维度，`build_chunk_frame` / `poll_ready_for` 跳过已切换维度的过期任务；缓存上限按维度分别淘汰。
  - `chunk_in` / `get_block_in` / `set_block_in` / `spawn_y_in` / `persist_chunk_in` 按维度读写 `.mca` 并经 `CoreSdk::generate_chunk_in` 路由到插件/自定义世界；原有无维度 API 全部委托主世界，零回退。
  - `switch_dimension_for(uuid, dimension)`：校验名称与引擎支持（`CoreSdk::supports_dimension` 或原版维度），清空客户端区块发送集、把玩家放到新维度出生点，先返回 `respawn` 帧（`respawn_payload_in`，`dataToKeep=3`）再重新下发视距/中心/出生区块/位置/属性/背包/时间等初始帧并排队后台区块。
  - `spawn_frames_for`：存档维度非主世界时，在标准初始帧前附加 `respawn` 帧切换客户端维度（登录基线仍是 overworld，随后 respawn 到保存维度）。
  - 方块破坏/放置/挖掘完成/反馈均作用于玩家当前维度；方块更新广播按维度过滤（`broadcast_except_in`），聊天保持全服广播。
  - `/spawn` 使用当前维度出生点；`respawn_for` 也使用当前维度。
- `codec::respawn_payload_in(dimension, game_type, data_to_keep)`；原 `respawn_payload` 保留为 overworld 包装（字节不变）。
- 新命令 `/dimension [overworld|nether|end]`（别名 `/dim`、`/world`）：无参数查询当前维度，带参数切换并提示；不支持/非法维度给出系统提示且不改变会话。

### 31.2 限制与边界

- 客户端可见维度以 26.4.1 内置的三大原版维度为准（类型 ID 0/1/2）；插件自定义维度可通过 `PlayWorld::switch_dimension_for` / `chunk_in` 等服务端 API 或已注册世界使用，但现代客户端若未在登录注册表中声明自定义维度键/类型可能拒绝 respawn，当前映射回退为类型 0。
- 世界时间仍为全局 overworld clock（`set_time` 使用 clock id 0）；`set_default_spawn_position` 仍指向主世界出生点（与原版世界出生点语义一致）。
- 未实现传送门/维度重力/流体差异等世界规则；跨维度实体与区块跨维度保存不在本层范围。

### 31.3 验证

- `cargo test -p qexed_play_world`：lib 22 passed（新增 `dimension` 规范化/路径测试、玩家 NBT 维度往返）、`multiworld` 2 passed（`/dimension nether/end/overworld` 的 respawn 类型 ID/名称/重新区块下发/重复切换、不支持维度与非法输入拒绝；下界方块写入 `DIM-1/region`、重载后仍在且主世界同坐标不受影响、退出保存维度后重新入服自动附加下界 respawn、同维度广播与跨维度隔离）、既有 `play_world` 3 + `m22_gameplay` 2 + `chunk_streaming` 2 全绿。
- `cargo check --workspace --all-targets` 无 error；`cargo test --workspace`（带进程插件二进制）136 套件 0 failed（`%TEMP%\opencode\qexed_test_workspace_m27.log`）；`qexed_bench all --strict` 11 项 `STRICT_OK`（`%TEMP%\opencode\bench_m27.log`）。

## 32. 服务端主 MC 版本插件化与 26.4.1 Play 逻辑独立插件（M28，2026-12-26）

把「服务端主要 MC 版本」做成插件可修改的共享句柄（只允许 `qexed_protocol` 支持的 54 个协议），并把原先硬编码在服务端入口的 26.4.1 原生 Play 世界逻辑迁为独立 T0 插件；默认行为与 54 协议矩阵零回退。

### 32.1 协议目录与主版本句柄（`qexed_protocol` / `qexed_sdk_core` / `qexed_status`）

- `qexed_protocol::version`：运行时版本目录（唯一数据源 `qexed_packet_id_table`）——`MIN_PROTOCOL=4`/`MAX_PROTOCOL=779`/`PROTOCOL_COUNT=54`/`DEFAULT_PRIMARY_PROTOCOL=779`、`supported_protocols()`、`allowed_primary_protocols()`、`is_supported_protocol(i32)`、`game_version_of_protocol(i32)`、`versions_of_protocol(i32)`、`resolve_protocol(&str)`（接受协议号与 `26.4.1`/`26.4`/`v26_4_1`/`1.21.4` 等版本名）；`ServerVersion` 共享原子句柄（默认 779 且 `explicit=false`；`set_primary`/`set_primary_version` 先校验受支持，非法返回 `VersionError::{UnsupportedProtocol, UnknownVersion}` 且不改变当前值；`clear()` 恢复默认）。`qexed_protocol` 新增 `qexed_packet_id_table`/`thiserror` 依赖。
- `qexed_sdk_core`：`CoreSdk::{server_version, primary_protocol, primary_game_version, primary_protocol_is_explicit, primary_protocol_owner, set_primary_protocol(plugin, i32), set_primary_game_version(plugin, &str), reset_primary_protocol(plugin), supported_protocols, is_protocol_supported, resolve_protocol}`；`CoreError::{UnsupportedProtocol, UnknownMinecraftVersion}`；按插件记录归属，`remove_plugin`/`clear_runtime` 回滚主版本到 779；`PluginManager::new` 把 `Arc<ServerVersion>` 注册为内核服务（与 `CoreSdk::server_version()` 同一状态）。
- `qexed_status`：`ServerSettings.server_version: Arc<ServerVersion>`（默认 `ServerVersion::default_server()`）；未显式覆盖时 Status 仍按客户端协议回显 `version.name/protocol`（54 协议测试零回退），插件显式设置后报告主版本名/协议号；`qexed_server` 将 `settings.server_version` 绑定 `manager.core().server_version()`。

### 32.2 26.4.1 Play 逻辑独立插件（`qexed_play_plugin`）

- 新增 `crates/plugin/qexed_play_plugin`（清单 id `qexed.play.26_4_1`，内嵌 `plugin.toml`，`runtime="static"`）：包裹 `qexed_play_world::{PlayWorld, PlayWorldHooks}`，`on_register` 经 `ctx.require::<CoreSdk>()`/`ctx.require::<HookRegistry>()` 创建世界并注册 `PlayHooks`；`ctx.on_cleanup` 移除本插件钩子并回滚其设置的主版本。
- 主版本门控：`PrimaryProtocolGate` 每次钩子调用检查 `CoreSdk::primary_protocol() == 779`；主版本被改为其它受支持版本时 26.4.1 插件自动停用（无 40ms tick/世界帧/命令/keepalive），回到 779 自动恢复；非法设置无法生效。
- `qexed_server`：移除 `ServerHooks` 硬绑定与 `qexed_play_world` 依赖，内建注册 `PlayWorldPlugin` 并直接以 `Arc::new(manager.hooks())` 交给 `Door::bind_with_hooks`；未加载该插件时 `HookRegistry::play_hooks()` 为 `None`，退化到 `qexed_play` 最小 Play 基线。真实 26.4.1 客户端方块破坏/放置、流式加载、多世界与持久化既有测试全绿。
- 边界：`qexed_translate::TARGET_PROTOCOL=779` 仍为核心权威转译基准；主版本设置当前体现于 Status 报告与 26.4.1 Play 插件启停；`qexed-pumpkin-worldgen` 外部进程插件协议 v1 不变。

### 32.3 验证

- `cargo test -p qexed_protocol --lib`：5 passed（新增版本目录/主版本 4 项）。
- `cargo test -p qexed_play_plugin`：6 passed（清单 id、注册/门控/非法版本/归属、未注册退化、`ServerVersion` 服务共享、禁用与退出清理回滚）；`qexed_status` `status_hooks` 4 passed（新增主版本覆盖与默认回显）。
- `cargo test -p qexed_server`：`play_break_place` 3 passed、`live_tick` 2 passed（真实子进程内建 `qexed.play.26_4_1` 生效）。
- `cargo check --workspace --all-targets` 无 error；`cargo test --workspace`（带 `QEXED_TEST_PROCESS_CHUNK_BIN`）139 套件 0 failed（日志 `%TEMP%\opencode\m28_workspace_tests.log`）；`qexed_bench all --strict` 11 项 `STRICT_OK`（日志 `%TEMP%\opencode\m28_bench.log`）。

## 33. 浅屿闲游 Paper 26.3 兼容底座（M29，2026-12-26）

把 `qexed_server` 从「仅 26.4.1 可玩」扩展为可承载 Paper 26.3（协议 777）子服：26.3 经 `qexed_translate` 投影到 779 权威 Play 层，新增 Paper 风格配置/`Done (Xs)!` 日志/Source RCON、Velocity modern forwarding 与 `bungeecord:main` `/server` 插件消息。未修改 `E:\浅屿闲游` 现有部署，Paper 生产栈保留可回滚。

### 33.1 26.3（777）原生 Play 世界启用与协议回归

- `qexed_play_world::supports_native_world(protocol)` 定义支持原生世界层的转译家族 `764..=779`（含 26.3/777、26.4.1/779）；`PlayWorldHooks` 与 `qexed_play_plugin::PrimaryProtocolGate` 的门控从 `protocol == 779` 放宽为该家族，主版本仍由 `CoreSdk` 控制，非法值仍被 `qexed_protocol` 拒绝。
- `qexed_protocol_test` 新增 `HeadlessMode::PlayReady`（真实原版客户端在收到 `handleLevelChunkWithLight` 后判定就绪）；`qexed_server/tests/play_26_3.rs` 以官方映射 26.3 无头客户端验证：进服 `outcome=Play`、`vanilla_protocol=777`、收到并解码 `level_chunk_with_light` 及中心/移动帧。
- 零回退：779 行为不变；764..=777 主版本也可启用原生 Play 世界。

### 33.2 Paper 风格配置、日志与 Source RCON

- 新增 `crates/config/qexed_properties`：Java `.properties` 解析（逻辑行拼接、`\:`/`\\` 等转义、`#`/`!` 注释、空白键值）；无外部依赖。
- `qexed_server::server_config`：`<QEXED_ROOT>/server.properties` 为默认值，`QEXED_*` 环境变量优先：
  - `server-ip` + `server-port` → `QEXED_BIND`（缺省仍 `0.0.0.0:25565`）
  - `motd` → `QEXED_MOTD`（默认 `A Qexed Server`）
  - `online-mode` → `QEXED_ONLINE_MODE`
  - `network-compression-threshold` → `QEXED_COMPRESSION_THRESHOLD`
  - `max-players` → `QEXED_MAX_PLAYERS`
  - `enable-rcon` / `rcon.port` / `rcon.password` → `QEXED_RCON_ENABLED` / `QEXED_RCON_PORT` / `QEXED_RCON_PASSWORD`（RCON host 取 `server-ip`，空为 `0.0.0.0`；`enable-rcon=true` 但密码为空时仅警告不启动）
  - `level-name` → 默认存档目录 `<root>/<level-name 或 world>`（显式 `QEXED_PLAY_SAVE_DIR`/`QEXED_SAVE_DIR` 优先）
  - 不映射 `view-distance`/`simulation-distance`/`level-type`/`gamemode`（受 PlayWorld 能力限制，保留环境变量入口）。
- 启动日志：保留 `qexed_server plugins: ...` / `qexed_server listening on ...`，新增 `qexed_server level-name: ...`、`qexed_server rcon listening on ...`、`qexed_server velocity forwarding: modern`（不输出 secret），并在监听就绪后输出 `Done ({:.3}s)! For help, type "help"`（兼容 `stack_ctl.py` 的 `Done \([0-9.,]+s\)!` 就绪判定）。
- 新增 `crates/status/qexed_rcon`：Source RCON TCP 服务。认证包成功只回单个 `type=2` 空包（兼容 `mc_rcon.py` 只读一包的实现）；认证失败回 `id=-1` 并断开；每个命令回复单个 `type=0` 响应，超长响应按 UTF-8 字符边界截断至 4000 字节。
- `qexed_sdk_core::server_command`：`ServerCommandRegistry`（插件注册/移除/列出命令，名称统一去 `/` 小写，冲突/空名校验）与 `CoreSdk::{register_server_command,unregister_server_command,server_commands,run_server_command}`；`remove_plugin`/`clear_runtime` 按归属清理。
- `qexed_plugin::HookRegistry`：维护在线玩家表（`OnlinePlayer { uuid, name, protocol }`，进入/离开 Play 由 `PlayHooks` 钩子维护，`online_players`/`online_player_count` 快照，清理时清空），供 RCON 查询。
- `qexed_server::rcon_commands` 内置命令：`list`（在线玩家+`max-players`）、`version`（qexed 与主版本）、`plugins`（启动快照：id/version/enabled）、`tps`（基于 tick 计数的估算值，封顶 20.0），其余分发到插件命令。
- 已知限制：RCON `plugins` 为启动时快照；`tps` 为估算值；`server.properties` 中未映射的 Paper 键不生效。

### 33.3 Velocity modern forwarding（`qexed_login` / `qexed_status` / `qexed_server`）

- `qexed_status::VelocityForwarding { secret }` 与 `ServerSettings.velocity_forwarding: Option<VelocityForwarding>`（默认 `None`，未启用时登录流程零变化）。
- `qexed_login::velocity`：只接受 forwarding version 1（本服务端请求版本，亦为 Paper `SUPPORTED_FORWARDING_VERSION`）与基础字段同形的 version 4（`MODERN_LAZY_SESSION`），拒绝 0/2/3/5；解析 `HmacSHA256(secret, payload)` 32 字节签名前缀（`hmac::Mac::verify_slice` 常量时间验签）+ `payload`（version VarInt、address String、uuid 16B、username String、properties VarInt count 每项 name/value/可选 signature）；限制属性 ≤16，拒绝尾随字节、空 secret、空用户名、负属性数；不强制 forwarded username 与 hello username 一致（对齐 Paper `VelocityProxy`）。
- 登录流程：启用 forwarding 后跳过本地 RSA/X25519 认证与加密（`should_authenticate=false`），在 Login 阶段 hello 之后立即发送 `minecraft:custom_query`（`message_id=0`、`channel="velocity:player_info"`、`data=[1]`），等待 `minecraft:custom_query_answer` 并验签，采用转发档案（UUID/用户名/属性）后照常执行 `hooks.on_profile`；direct-play/configuration/26.4 三流程一致。协议 <393（无 `custom_query`）直接失败。
- 错误：`LoginError::VelocityForwarding(String)`；`disconnect_text()` 统一为 `"This server requires you to connect with Velocity."`，不泄露验签细节。
- 配置：`qexed_server::server_config` 解析 `<root>/config/paper-global.yml` 的 `proxies.velocity.{enabled,forwarding-mode,secret}`（简单缩进映射，支持引号与行尾注释；实际服务器配置里 `enabled/online-mode/secret/forwarding-mode` 顺序已覆盖）；`QEXED_VELOCITY_ENABLED`/`QEXED_VELOCITY_SECRET`/`QEXED_VELOCITY_SECRET_FILE` 优先（secret 文件相对 root 并去尾部换行）。`enabled=true` 时只接受 `forwarding-mode: modern` 且 secret 非空，否则启动报错；`enabled=true` 后与 `server.properties` 的 `online-mode` 取值无关。
- 推断边界：`custom_query` 时机与 `message_id=0` 基于 Paper/Velocity 登录期插件查询语义，尚未与真实 Velocity 代理联调（真实代理部署验证留待 M30）。

### 33.4 Play 插件消息（`bungeecord:main`）与 `/server <name>`

- `qexed_play_world::codec`：新增 779 常量 `PACKET_CUSTOM_PAYLOAD="minecraft:custom_payload"`、`SERVERBOUND_CUSTOM_PAYLOAD=22`、`BUNGEECORD_CHANNEL_MODERN="bungeecord:main"`；`write_java_utf`（Modified UTF-8 + u16 大端长度，NUL→`C0 80`、BMP 3 字节、补充字符 UTF-16 代理对 6 字节）、`bungeecord_connect_payload(server)`（Java `writeUTF("Connect") + writeUTF(server)`）、`custom_payload_payload(channel,data)`（VarInt 长度 String + RestBuffer）、`parse_custom_payload`。
- `qexed_play_world::commands`：新增 `Command::Server { name: Option<String> }`（`/server` 与 `/help` 行）；`validate_server_name` 要求非空、≤128 字节、不含空白/控制字符。
- `qexed_play_world::world`：`execute_command_for` 处理 `/server`：无参回 `用法：/server <name>`；非法名回错误提示；合法名先回 `正在发送你到 <name>...`，再推送 779 `minecraft:custom_payload`（通道 `bungeecord:main`，载荷为 Connect）；不主动断开连接，跨服由代理执行（对齐 Velocity `BungeeCordMessageResponder`）。
- 转译：
  - `ProtocolStepLegacy`（764..=777，含 26.3）：`custom_payload` 无需特殊处理，779→目标仅重映射 Play CB 包 ID（779=25，777=24），`channel:String + data:RestBuffer` 原样透传。
  - `ProtocolStep340`：新增 `bungeecord:main` → `BungeeCord` 映射（`minecraft:brand` → `MC|Brand` 既有；其余合法 `|` 通道透传，含 `:` 的通道丢弃）。
  - `ProtocolStepLegacyPlay`（37 协议）：出站白名单加入 `minecraft:custom_payload`（2→3 帧，drop 143→142）；`project_custom_payload` 对 1.13+ 原样透传、1.12.2 及更早映射 `minecraft:brand`→`MC|Brand`、`bungeecord:main`→`BungeeCord` 并丢弃其它含 `:` 通道、1.7.x（4/5）追加 `ShortByteArray` u16 大端长度前缀。
- 已知限制：`/server` 目标名为客户端提供的字符串，未知服务器由代理处理；仅 764..=779 原生世界流程会执行该命令。

### 33.5 验证

- `cargo test -p qexed_play_world -p qexed_translate -p qexed_login`：全绿，0 failed；其中 `qexed_login` lib 9 + `login_direct` 1 + `login_hooks` 3 + `state_hardening` 6 + `velocity_forwarding` 4；`qexed_play_world` lib 27 + `chunk_streaming` 2 + `m22_gameplay` 3 + `multiworld` 2 + `play_world` 2；`qexed_translate` lib 3 + `chain` 9 + `context` 5 + `infra_hooks` 4 + `mappings` 6 + `network_translator` 7 + `packet_roundtrip` 5 + `protocol_340` 8 + `protocol_772` 9 + `protocol_legacy` 10 + `protocol_legacy_play` 11（日志 `%TEMP%\opencode\m29_t293_world_translate_login.log`）。
- `qexed_server`：`--bin qexed_server` 11 passed；`paper_config_rcon` 2 passed；`play_26_3` 1 passed（真实官方映射 26.3 无头客户端 `PlayReady`）；`velocity_forwarding` 1 passed（真实 26.3 服务端子进程：`paper-global.yml` 启用 modern forwarding、登录期 `custom_query`、合法签名档案透传、无转发数据统一断开文案、启动日志不泄露 secret）；`play_break_place` 3 passed 零回归。
- `qexed_properties` 5 passed；`qexed_rcon` lib 3 + TCP 3 passed；`qexed_sdk_core` 命令注册表测试与 `qexed_plugin` 在线玩家表测试全绿。
- 真实跨 crate：`cargo check --workspace --all-targets` 无 error（日志 `%TEMP%\opencode\m29_workspace_check.log`）；`cargo test --workspace`（带 `QEXED_TEST_PROCESS_CHUNK_BIN`）148 套件 0 failed（日志 `%TEMP%\opencode\m29_workspace_tests.log`）；`qexed_bench all --strict` 11 项 `STRICT_OK`（日志 `%TEMP%\opencode\m29_bench.log`）。
- 证据级别：单元/集成/真实 26.3 无头客户端与真实子进程均为**实测**；与真实 Velocity 代理的端到端联调、真实 Paper 客户端双屏测试与 `E:\浅屿闲游` 切换尚未执行（留待 M30）。

---

## 34. T1 原生动态库插件运行时（runtime = "native"，M34，2026-12-27）

本轮把 T1 从清单层的 `PluginRuntime::Native` 枚举完善为可用的原生动态库运行时：新增版本化 C ABI v1（`qexed_native_abi`）、宿主加载器与适配器（`qexed_plugin::native`）以及实现全部符号的示例 `cdylib`（`qexed_native_example`）。T0 静态插件仍是编译期零 FFI 的一等实现路径，`runtime = "process"` 进程插件走通用帧协议并以子进程隔离；T1 位于两者之间——同进程直接函数调用、无序列化开销，承担受信任的高性能玩法/逻辑扩展。`PluginManager::new` 现同时默认注册 `ProcessLoader` 与 `NativeLoader`（外加使用方追加的 `StaticLoader`），因此把动态库与 `plugin.toml` 放入 `<QEXED_ROOT>/plugins/<dir>/` 即可插拔，无需改动服务端代码。

### 34.1 ABI v1（`qexed_native_abi`）

- `NATIVE_ABI_VERSION = 1`；仅依赖 `core`，所有跨边界结构体 `#[repr(C)]`，不透明插件句柄为 `*mut c_void`（插件 `create` 分配、`destroy` 释放），字符串统一 UTF-8 `(ptr, len)` 而非 NUL 结尾。
- 必需导出符号（8 个）：`qexed_native_abi_version`、`qexed_native_describe`、`qexed_native_create`、`qexed_native_register`、`qexed_native_enable`、`qexed_native_disable`、`qexed_native_unload`、`qexed_native_destroy`。可选导出符号（4 个）：`qexed_native_tick`、`qexed_native_call`、`qexed_native_entity_tick_batch`、`qexed_native_generate_chunk`。生命周期为 `create → describe/register → enable → [tick / call / entity_tick_batch / generate_chunk] → disable → unload → destroy`。
- `NativePluginInfo`：`abi_version`、`(id_ptr, id_len)`、`(version_ptr, version_len)`、`flags`；`id`/`version` 指向动态库生命周期内有效的静态 UTF-8 字符串。
- `NativeHostApi`：`struct_size` / `abi_version` / `user_data` 加 6 个可空函数指针，插件必须先判空再调用：
  - `log(level, ptr, len)`：`0` error / `1` warn / `2` info / `3` debug / `4` trace；
  - `config_read(user_data, path, out)` / `config_write(user_data, path, data)`：读写插件配置目录内文件；
  - `call_service(user_data, service, method, req, out)`：调用其它插件的远程服务；
  - `register_command(user_data, name, description, callback, callback_user_data)`：注册服务端命令，`args` 为 JSON 数组字符串；
  - `register_tick(user_data, interval_ms, callback, callback_user_data)`：注册按间隔触发的 tick 回调。
- 两段式输出约定（凡带 `(out_ptr, out_cap)` 的调用统一遵循）：`out_ptr == null && out_cap == 0` 查询所需字节数并返回 `>= 0`；`NATIVE_BUFFER_TOO_SMALL = -2` 表示缓冲不足；`NATIVE_ERR = -1` 表示错误；成功写入输出并返回写入字节数（`>= 0`）。宿主侧 `call_output_two_phase` 负责查询/扩容（上限 4 MiB），插件侧 `write_output` 生成合规返回值。
- `NativeEntityState` 与内核 `qexed_kernel::engine::EntityState` 字段一一对应，共 56 字节：`entity_id: u64`、`type_raw_id: u32`（`RawId.0` 固定宽度，偏移 8）、`pos: [f64; 3]`（偏移 16）、`yaw: f32`（40）、`pitch: f32`（44）、`alive: u8`（48，`ALIVE_TRUE = 1` / `ALIVE_FALSE = 0`）；`bool` 以 `u8` 跨边界，避免 Rust `bool` 布局假设。

### 34.2 NativeLoader / NativePlugin（`qexed_plugin::native`）

- **发现**：`NativeLoader::discover` 扫描 `<plugins_dir>/*/plugin.toml`，仅接管 `runtime = "native"`。`raw_declares_native` 复用 `raw_declares_runtime(text, "native")` 粗判原始 TOML，使 `StaticLoader`/`ProcessLoader` 对 native 清单静默跳过、非法清单只在 `NativeLoader` 报一次，三个运行时互不重复报错。
- **entry 解析**：`resolve_library_candidates` 以 `entry` 相对插件目录（允许绝对路径）依次尝试：原样、追加平台后缀 `DLL_SUFFIX`（Windows `.dll` / Linux `.so` / macOS `.dylib`）、Unix `DLL_PREFIX`（`lib`）+ 后缀；取第一个存在的文件。
- **校验**：`qexed_native_abi_version() == NATIVE_ABI_VERSION`；`describe` 的 `abi_version` 一致、`id`/`version` 为非空 UTF-8、`describe.id == manifest.id`（版本不同仅告警）；8 个必需符号齐全，否则返回 `KernelError::Loader`。校验通过后 `keep_library` 永久保留 `libloading::Library`。
- **不 dlclose**：进程级 `NATIVE_LIBRARIES: OnceLock<Mutex<Vec<Library>>>` 保存库句柄，永不释放；禁用/卸载只调用插件 `unload`/`destroy`，函数指针与库同寿；同一路径可重复加载并创建新实例（重载不触发 `dlclose` 后的代码页失效）。
- **生命周期与内核语义**：内核 `PluginHost::disable` 会回滚注册项并重置 `registered = false`，其后 `unload` 不再调用 `on_unload`。因此 `NativePlugin::on_disable` 先调用插件 `disable`，再 `teardown(true)` 完成插件 `unload`/`destroy`（置 `active = false`、清空待注册项）；`on_unload` 仅作为未启用插件的兜底；`Drop` 只做 `destroy`（带 `catch_unwind`）防止句柄泄漏。
- **Host API 细节**：`NativeHostState`（`Arc` 地址固定）经 `user_data` 传给插件；`active: AtomicBool` 在 teardown 后拒绝后续回调。
  - `log` 回调不带 `user_data`，使用最近注册/启用的 native 插件 id 作为前缀 `[native:<id>]`，`target = "qexed_native"`。
  - `config_read`/`config_write` 限定在 `<root>/plugins/<id>/config`：`safe_config_rel` 拒绝空路径、绝对路径、`..`、反斜杠与 NUL，仅允许 `Normal`/`CurDir` 段；能力路径为 `config/<rel>`，按 `Capabilities::allows_fs_read`/`allows_fs_write` 或 `**` 递归前缀匹配判定，能力为空默认拒绝（写失败返回 `-1`，读失败返回 `NATIVE_ERR`）。
  - `call_service` 转发 `CoreSdk::call_remote`；`register_command` 收集请求后由 `on_register` 落实为 `ServerCommand::register_server_command`，并挂 `ctx.on_cleanup` 反注册。
- **tick**：若库导出 `qexed_native_tick` 优先，注册 `Phase::PreTick` 的 `native:tick` 系统每 tick 调用（并记录 `PluginBudget::record_tick`，超预算告警）；否则消费插件在 `register` 期间通过 `host.register_tick` 提交的回调，按 `interval_ms` 节流注册到同一 `Phase::PreTick`/`native:tick` 系统。两者不会重复注册。
- **扩展适配器**：
  - `qexed_native_call` → `NativeRemoteService`（`RemoteService`），经 `CoreSdk::register_remote_service(&id, id, svc)` 以插件 id 暴露远程方法；
  - `qexed_native_generate_chunk` → `NativeChunkSource`（`ChunkSource`），种子取 `QEXED_WORLD_SEED`（默认 `12345`）、默认维度 `minecraft:overworld`，经 `CoreSdk::switch_chunk(&id, source, EngineMode::Optimized)` 替换主引擎，并在 `ctx.on_cleanup` 调用 `core.remove_plugin(&id)` 回退原版区块引擎；
  - `NativePlugin::entity_behavior()` → `NativeEntityBehavior`（`EntityBehavior`）：把 `&mut [EntityState]` 一次转换为 `Vec<NativeEntityState>`、单次 FFI 批量调用 `qexed_native_entity_tick_batch` 后再转换回内核状态，避免逐实体跨界。

### 34.3 示例插件与安装（`qexed_native_example`）

- 导出全部 8 个必需符号与 4 个可选符号；所有日志经 `NativeHostApi.log` 输出，不直接打印 stdout。
- `register`：通过 Host API 注册服务端命令 `nativeping`（返回 `pong:<JSON 参数数组>`）、请求 50ms tick 回调，并在能力允许时写入 `config/state.txt`；`qexed_native_tick` 每 tick 累计计数；`unload` 写 `config/unloaded.txt` 供生命周期断言。
- `qexed_native_call` 支持 `ping`（`pong`）、`state`（`phase/ticks/config_writes/config_reads/commands/register_tick_calls`）、`echo`（原样返回）、`write_config`（`<相对路径>\n<内容>`）、`read_config`（默认 `state.txt`）、`call_service`（`<service>\n<method>\n<payload>`）、`fail`（错误码 `-1`）。
- `qexed_native_generate_chunk` 返回 `NATIVE_CHUNK:<x>:<z>`；`qexed_native_entity_tick_batch` 对整批实体执行 `pos[1] += 1.0`、`yaw += 1.0`。
- 清单示例 `crates/plugin/qexed_native_example/plugin/plugin.toml`：

```toml
id = "qexed.native.example"
version = "0.1.0"
api = "0.1"
runtime = "native"
entry = "qexed_native_example"

[capabilities]
"fs.read" = ["config/**"]
"fs.write" = ["config/**"]
tick_budget_ms = 50.0
```

- 安装：`cargo build -p qexed_native_example` 后把动态库（Windows `qexed_native_example.dll` / Linux `libqexed_native_example.so` / macOS `libqexed_native_example.dylib`）与 `plugin/plugin.toml` 同放于 `<QEXED_ROOT>/plugins/<dir>/`，启动服务端即自动发现、加载与启用；`entry` 无需写平台前后缀。

### 34.4 安全边界与已知限制

- T1 与 T0/Process 同属**受信任插件**：同进程执行，`NativeSymbols`/`NativeHandle` 与 `NativePlugin` 的 `unsafe impl Send`（及 `Sync`）均附 SAFETY 说明——库句柄永不 `dlclose`、函数指针始终有效、生命周期由 `PluginHost` 串行化、回调仅在插件 active 期间执行。插件跨越 `destroy` 访问 `NativeHostApi.user_data` 属未定义行为；插件 panic/段错误/内存破坏的风险由信任模型承担，不提供 WASM 级沙箱。
- 已知限制：
  - `NativeHostLogFn` 无 `user_data`，多插件交错日志的 `[native:<id>]` 前缀取最近注册/启用的插件 id，并发交错时可能不精确；
  - `host.register_tick` 的集成路径在示例插件中因导出 `qexed_native_tick` 而被优先生效路径覆盖，收集/节流逻辑由 `native.rs` 单测覆盖；
  - 不热卸载：`Library` 句柄进程级永久保留（代际保留策略），禁用/重载仅释放插件实例并新建实例，频繁更换不同 `.dll`/`.so` 路径会持续累积库句柄。

### 34.5 验证记录

| 检查（Docker `vsc-qexed_r1` 镜像、`--cpus 4`、独立 target/cargo volume） | 结果 |
|---|---|
| `cargo check -p qexed_native_abi -p qexed_native_example -p qexed_plugin --all-targets` | 0 error |
| `cargo build -p qexed_native_example --locked` | 0 |
| `cargo test -p qexed_native_abi -p qexed_plugin --locked` | 33 passed（含 4 个 `native_plugin` 集成用例：失败仅报一次、完整生命周期/命令/远程服务/tick/配置/区块/卸载与重载、无写能力拒绝、10k 实体一次批量 tick） |
| `cargo clippy ... -D clippy::disallowed_macros` | 0 error |

Windows 宿主机补充验证：`cargo check --workspace --all-targets` 无 error；`cargo test -p qexed_plugin --test native_plugin --locked` 4 passed（真实 `.dll` 加载/重载）。本轮未启停 5 服、未操作用户游戏窗口。