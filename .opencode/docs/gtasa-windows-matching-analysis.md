# gtasa-windows-matching 引擎机制分析与 qexed r1 优化参考报告

> 任务：M32.1 并行研究（只读分析，不修改 qexed 源码）。本报告是唯一写入 qexed 仓库的文件。
>
> - 分析日期：2026-12-27
> - GTASA 参考仓库：<https://github.com/Almamu/gtasa-windows-matching>
> - 克隆路径：`E:\code\gtasa-windows-matching`
> - 固定 commit：`ea41f44e753c5fc22fce41bf5ec6ef0f038582de`（2026-12-23，`Symbols file: the source revision on its build line, and a download for retail 1.0 (#46) (#47)`）
> - GTASA 仓库许可证：**GPL-3.0**（`LICENSE` 首部为 GNU GENERAL PUBLIC LICENSE Version 3）；qexed 本体许可证：MIT
> - qexed 对照快照：`E:\code\qexed_r1`，`HEAD = 9c64d6c09c66c05102ec2a22ab36dda356d06955`。分析期间工作区存在其他 Worker 的并发修改（`codec.rs`、`registry.rs`、`lib.rs`、未跟踪的 `menus.rs` 等），`world.rs` 读到的是该时点快照，**行号可能随并发修改漂移**；本报告只记录现象与设计建议，不依赖其编译状态。
> - 合规声明：GTASA 仓库为 GPL-3.0，qexed 为 MIT。本报告仅做架构/机制层面的学习与对照，**没有复制 GPL 源码，也没有做逐行翻译或标识符级照搬**。凡是受 GTA 机制启发的内容，均标注为「受其启发，独立重新设计」，并给出原创的 Rust 设计。后续实现 Agent 必须先读本报告、用干净室方式重新设计，禁止打开 GPL 源码逐行对照翻译。

---

## 1. 仓库信息与目录概览

### 1.1 仓库性质

- README 明确说明：本仓库是 **GTA San Andreas PC 1.0 的字节级匹配反编译（matching decompilation）**，只保证构建出与原版逐字节一致的 exe；bug 修复、Linux/macOS/64 位移植、发布版在 `Almamu/sa_modern`，本仓库不包含可移植引擎，也不含游戏资源。
- 源码来自对原版二进制函数逐个反编成 C++（`src/`），尚未反编的部分留在 `asm/`（按函数拆分的反汇编），由链接脚本放回原地址。
- 因此源码具有明显的「反编译复原」特征：大量头文件标注 `// Partial: declarations are added as decompiled units need them.`；注释主要记录 `cl 13` 编译器匹配、寄存器顺序、`FAKEMATCH` 等；部分函数是空实现或已知不完整（例如 `CStreaming::UpdateMemoryUsed`、`CStreaming::DeleteFarAwayRwObjects` 为空函数，`CStreaming::DeleteAllRwObjects` 直接遍历全图扇区）。我们只把它当作**原版机制的权威行为参考**，不把它当现代工程代码质量范本。
- 未尝试编译/运行（需要 VS.NET 2002 / VC6 / RenderWare 3.6 SDK / 原版资源，任务不要求）。

### 1.2 规模与语言

| 项目 | 数据 |
|---|---|
| 顶层目录 | `src/`（`Game/` 与 `RenderWare/`）、`asm/`、`docs/`、`tools/`、`ide/`、`thirdparty/`、`link/`、`nix/` |
| 全仓库文件（不含 `.git`） | 4982 个 |
| 扩展名分布 | `.md` 3405、`.h` 639、`.cpp` 384、`.c` 261、`.asm` 90、`.py` 49 等 |
| `src/Game` | 393 个 `.h` + 372 个 `.cpp`（另有 2 个 `.c`） |
| `src/RenderWare` | 本快照下未见文件（目录为空或未展开） |
| `docs/` | 3393 个 `.md`，主体是反编译症状日志 `docs/journal/`、`docs/symptoms/`，**不是架构文档**；架构信息需要直接从 `src/Game` 源码读 |
| `asm/` | 87 个文件 |
| 主要 `src/Game` 子目录（`.cpp+.h` 文件数） | `Core` 101、`Renderer` 69、`Task` 54、`Collision` 25、`ModelInfo` 19、`Control`、`Peds`、`Vehicles`、`Objects`、`Buildings`、`Audio`、`Animation`、`SaveLoad`(7)、`Event`(7)、`Network`(5) 等 |

> 说明：文档数量大是因为每个匹配过程都留存 journal；不要误以为仓库自带 3000 篇设计文档。

### 1.3 本次重点关注的实际源码文件

GTASA 侧与「区块/实体等引擎机制」真正相关的实现集中在：

- 流式资源：`src/Game/Renderer/Streaming.h`、`src/Game/Renderer/streaming.cpp`
- 世界/扇区/查询：`src/Game/Core/World.h`、`World.cpp`、`Sector.h`、`QuadTree.h/.cpp`、`EntryInfoNode.h`、`EntryInfoList.cpp`
- 实体与池：`src/Game/Core/Entity.h/.cpp`、`Physical.h/.cpp`、`Pools.h/.cpp`、`Templates/Pool.h`、`PtrList.h/.cpp`、`references.cpp`、`Core/Device` 相关 `dma.h`
- 渲染/LOD/可见性：`src/Game/Core/Renderer.h/.cpp`、`Renderer/worldscan.h/.cpp`、`Renderer/occlusion.h/.cpp`、`RwStuff/VisibilityPlugins.h/.cpp`
- 调度/时间/负载：`src/Game/Core/Main.cpp`、`Game.cpp`、`Timer.h/.cpp`、`LoadMonitor.h/.cpp`
- 场景/资源分块：`src/Game/Buildings/IplStore.h/.cpp`、`Collision/ColStore.h/.cpp`、`Collision/ColAccel.h`
- 事件/任务：`src/Game/Event/EventGroup.h/.cpp`、`Task/TaskManager.h/.cpp`
- 缓存加速/存档：`src/Game/ModelInfo/ModelInfoAccel.h/.cpp`、`SaveLoad/GenericGameStorage.h/.cpp`、`GenericGameStorage_overlap.cpp`
- 模板设施：`src/Game/Templates/LinkList.h`、`Store.h`

---

## 2. GTASA 架构与关键机制总览（附源码证据）

> 以下路径均相对 `E:\code\gtasa-windows-matching`。行号来自本报告固定 commit。

### 2.1 流式世界 / 资源加载（`CStreaming`）

**数据模型：全局资源表 + 双向请求/已加载链表 + 标志位**

- `src/Game/Renderer/Streaming.h:28-36`：用资源 ID 区间把不同资源类型塞进同一张索引表：模型 `0..20000`、TXD `+20000`、COL `+25000`、IPL `+25255`、DAT/寻路 `+25511`、IFP 动画 `+25575`、脚本 `+26230` 等，总共 `NUM_RESOURCE_IDS = 26316`（`:36`）。即**统一资源命名空间**，一种资源一个槽位。
- `src/Game/Renderer/Streaming.h:68-104`：每个资源槽 `CStreamingInfo` 仅约 0x14 字节：`m_nextIndex/m_prevIndex`（侵入式链表指针，索引而非指针）、`m_nextModelOnCd`、`m_flags`、`m_image`、`m_cdPosn/m_cdSize`、`m_status`。状态机 `:58-65`：`NOTLOADED → LOADREQUESTED → LOADING → LOADED`（另有 `LOADING_LARGEFILE`）。
- 标志位 `:16-26`：`ONHARDDRIVE`、`DONTDELETE`、`MISSION_REQUIRED`、`FORCE_LOAD`、`PRIORITY_LOAD`、`LOADSCENE`、`READFROMHD`、`CPU_TEXTURE`。这些「钉住/强制/优先」语义正是防误删与抢占的核心。
- 全局静态：`ms_pStartLoadedList/ms_pEndLoadedList`（已加载链表，按最近使用排序）、`ms_pStartRequestedList/ms_pEndRequestedList`（请求链表）、`ms_numModelsRequested`、`ms_numPriorityRequests`、`ms_memoryUsed`、`ms_memoryAvailable`、`ms_channel[2]`、`ms_rwObjectInstances`（`Streaming.h:311-341`）。

**请求与去重**

- `streaming.cpp:778-840` `CStreaming::RequestModel`：
  - 已 `LOADREQUESTED` 时只升级 `PRIORITY_LOAD` 标志并计数（`:785-792`），不重复入队；
  - 已 `LOADED` 时如果存在链表里则移到已加载链头（`:798-810`），等价于「最近使用」更新；
  - 首次请求时自动连带请求依赖：模型的 TXD（`:819-823`）、动画 IFP（`:821-823`）、TXD 的父 TXD（`:825-830`）；
  - 入请求链表尾部，`ms_numModelsRequested++`（`:831-835`）。
- `streaming.cpp:455-471` `PurgeRequestList`：从请求链表尾部（最旧）回扫，删掉没有 `DONTDELETE|MISSION_REQUIRED|FORCE_LOAD|PRIORITY_LOAD` 保护的请求，防止请求列表只增不减。
- `streaming.cpp:473-476` `IsVeryBusy`：`加载优先级中 || 请求数 > 5` 即视为繁忙，后续用它**跳过非关键流式工作**（`Update` 中 `:423-427`、`Game.cpp:549-558` 中流式耗时超过阈值时传 `false` 关闭人口生成）。

**优先级、双通道与按帧预算**

- `Streaming.h:41-42`：`NUM_STREAMING_CHANNELS = 2`，每通道每批最多读 `NUM_STREAMING_CHANNEL_MODELS = 16` 个资源；`:337-338` 每通道一块流式缓冲区。
- `streaming.cpp:389-453` `CStreaming::Update`（每帧主入口）：按相机高度决定请求普通模型（半径 `STREAMING_RADIUS = 80`，`:203`）或远景 LOD 模型（`AddLodsToRequestList`，`:408-409`）；车辆/行人/区域模型按 `IsVeryBusy` 条件跳过；`LoadRequestedModels()` 做**每帧只推进一两个通道**的异步加载；随后按玩家位置更新碰撞 `CColStore` 与 IPL `CIplStore` 的按需加载；最后清理请求表。
- `streaming.cpp:1609-1629` `LoadRequestedModels`：用 `static currentChannel` 交替推进两个通道；空闲通道发起 `RequestModelStream`，加载通道由 `ProcessLoadingChannel` 收尾；同一帧不会把所有通道同步等完。
- `streaming.cpp:1469-1602` `RequestModelStream`：从请求链表挑一个资源（`GetNextFileOnCd`），然后在 `totalSize + size <= 缓冲区` 且不超过 16 个的预算内打包**同一批相邻 CD 扇区的资源**，一次读入通道缓冲区，`CdStreamRead` 异步提交（`:1597`）。大文件（TXD 等）走 `STATUS_LOADING_LARGEFILE` 分帧续传（`:1232-1237`、`ConvertBufferToObject` `:1060-1065`）。
- `streaming.cpp:1300-1395` `GetNextFileOnCd`：扫描请求链表，先跳过非优先级请求（存在优先请求时），检查依赖就绪后，选择「物理位置在 CD 上最接近上次读位置」的资源（`:1371-1382`），否则退化为全局最小位置；优先请求全不可用时清空优先级计数并递归降级（`:1388-1392`）。这是光盘时代减少寻道的优化；服务器上可类比为**同区域/相邻区块合并 I/O、同一磁盘文件批量写**，但不需要模仿 CD 寻道。
- `streaming.cpp:1635-1691` `LoadAllRequestedModels(bool bPriorityRequestsOnly)`：显式等待型加载，带重入保护 `bInsideLoadAll`，循环上限 `MAX(10, 2 * ms_numModelsRequested)`，每次同步一个通道并交替推进；支持只等优先请求（用于 IPL/COL 强制到齐）。

**内存预算与逐出**

- `streaming.cpp:2030-2043` `MakeSpaceFor(bytes)`：在真正解析模型前，如果 `ms_memoryUsed >= ms_memoryAvailable - bytes`，循环 `RemoveLeastUsedModel(STRFLAG_LOADSCENE)`；无法再删时调用 `DeleteRwObjectsBehindCamera(ms_memoryAvailable - bytes)` 按相机后方/视锥外释放实例。
- `streaming.cpp:2094-2148` `DeleteLeastUsedEntityRwObject`：从 `ms_rwObjectInstances` 链表尾部（最久未渲染）向前找，满足「正在加载场景 / 不可见 / 不在当前区域 / 超出 LOD 距离+50 / 超出远裁剪面+包围球半径」且无保护标志时 `DeleteRwObject`，模型引用为 0 才 `RemoveModel`（`:2135-2139`）。跳过玩家正站立的实体（`:2132-2133`）。
- `streaming.cpp:2157-2355` `DeleteRwObjectsBehindCamera`：按相机朝向把扇区划分为「后方」与「视锥外」两段扫描，直到释放够 `memory` 为止；每帧只做有限工作。
- `streaming.cpp:2357-2440` `RemoveLeastUsedModel`：在已加载链表尾部挑选可删除模型（释放足够字节即停）。
- 使用顺序由渲染更新：`streaming.cpp:2069-2092` `RenderEntity` 把本帧渲染到的实体 link 移到 `ms_rwObjectInstances` 表头，`DeleteLeastUsedEntityRwObject` 从尾部回收——**LRU 思想的实例级实现**。
- `streaming.cpp:1752-1803` `LoadScene`：传送/场景切换时同步清理旧请求（保留 `LOADSCENE` 等保护）、`DeleteAllRwObjects`、请求大建筑/LOD、加载 IPL、等待所有请求、再按新位置请求普通模型并实例化，最后清标志。这是唯一大段同步阻塞路径。
- 体量/类型配额：`Streaming.h:50-55` 默认流式内存 50MB、默认车辆模型 22 个、`NUM_RW_OBJECT_INSTANCES = 1000`；`streaming.cpp` 中还有 `desiredNumVehiclesLoaded = 12`（`:194`）、`MAX_PEDS_LOADED`（`Streaming.h:46`）等**按类型保留槽位**的配额（如 `ProcessLoadingChannel` `:1250-1260` 在车辆数满时先淘汰旧车模型）。

**分块场景资源（IPL / COL）**

- `src/Game/Buildings/IplStore.h:16-31`：每个 IPL 槽 `IplDef` 带包围盒 `bb`、名称、建筑/虚拟体索引区间、`loaded/required/ignore/...` 状态。
- `IplStore.cpp:653-672` `SetIplsRequired`：用 `CQuadTreeNode::ForAllMatching(CVector2D(posn), cb)` 在四叉树里找**点位置命中的 IPL 包围盒**，对命中项打 `required` 标记；跨区域时用缩小后的包围盒（`ReducedBB`）。
- `IplStore.cpp:674-764` `LoadIpls`：用车辆速度做**位置前瞻**（`:685-688`，最多前推 40 单位），把命中项请求为 `FORCE_LOAD | PRIORITY_LOAD`；同时把任务关键实体（`MissionCleanUp` 的车辆/行人）所在位置的 IPL 也标 required（`:696-737`），防止任务对象脚下没碰撞/建筑；本轮不再 required 的已加载 IPL 直接 `RemoveIpl`（`:752-757`）。
- `IplStore.cpp:766-806` `EnsureIplsAreInMemory`：对关键且尚未加载的 IPL，挂起计时器并同步 `LoadAllRequestedModels(true)` 后恢复——只在极少数关键路径阻塞。
- `ColStore.cpp:243-260` 同样用四叉树按位置打 `required`；`:262-333` `LoadCollision` 带车辆前瞻（`COLSTORE_VEHICLE_LOOKAHEAD = 20`，`ColStore.h:38`）并处理任务实体；`:336-371` `EnsureCollisionIsInMemory` 对关键碰撞同步等加载；`ColStore.h:12-37` 定义 `ColDef { bb, firstModel..lastModel, refCount, loaded, required, inMemoryAlways, interior }`，支持引用计数与常驻项。
- 四叉树本身：`src/Game/Core/QuadTree.h:10-49`（节点池 400，四叉子树 + 叶子数据侵入式链表）；`QuadTree.cpp:60-75` `GetAllMatching(rect)` 遍历命中子树的全部叶数据（不裁剪数据项自身包围盒），`:81-94` `GetAllMatching(point)` 只下钻到唯一子节点；`QuadTree.cpp:130-...` `FindSector`。`ColStore.cpp:54` 与 `IplStore.cpp:77` 分别建全局四叉树做「按点找区域资源」。
- 资源级依赖/引用：TXD `CTxdStore::AddRef/RemoveRef`（`streaming.cpp:981-1020`）、碰撞 `CColStore::AddRef/RemoveRef`（`ColStore.cpp:172-193`）。

### 2.2 实体与对象管理

**实体表示：紧凑 POD + 位标志 + 虚表**

- `src/Game/Core/Entity.h:65-126`：`CEntity` 继承 `CPlaceable`，核心字段仅：`m_pRwObject`（渲染对象句柄，可为空=未实例化）、32 位 `CFlags` 位域（是否可见/静态/大建筑/禁止流式删除/正在渲染/隧道/水下等）、`m_nModelIndex`、`pReferences`（反向引用表头）、`m_pLastRenderedLink`、`m_nScanCode`（16 位遍历去重戳）、`m_iplIndex`、`m_areaCode`、`m_pLod`、`numLodChildren`、`numLodChildrenRendered`、`CEntityInfo { 3 位类型 + 5 位子状态 }`。LOD 用**父子指针 + 已渲染子计数**而不是容器。
- 类型：`ENTITY_TYPE_BUILDING/VEHICLE/PED/OBJECT/DUMMY/NOTINPOOLS`（`Entity.h:34-43`）。物理类：`CPhysical`（`Physical.h:87-121`，含 `m_listEntryInfo`、`m_pMovingListNode`、`RemoveAndAdd/AddToMovingList/RemoveFromMovingList`）。
- 引用失效：`src/Game/Core/references.cpp:43-120` `CEntity::RegisterReference(CEntity **ppAddress)` 登记指向实体的外部指针；实体销毁时 `CleanUpOldReference`（`:122`）把外部指针置空；池满时对 ped/vehicle/object 池逐个 `PruneReferences` 回收引用节点（`:65-103`）；`CWorld::Process` 每 64 帧 `CReferences::PruneAllReferencesInWorld`（`World.cpp:1664-1666`，`references.cpp:213-...`）。`dma.h:49-62` 提供 `TIDYREF/REGREF` 宏。本质是**用额外链表保证裸指针不会悬空**；Rust 中可用「代际句柄 + 显式清理」取得同样安全性。

**对象池：固定容量 + 槽位标志字节 + 代际（引用）计数**

- `src/Game/Core/Pools.h:29-52` 固定各池大小：指针节点单链 70000、双链 3200、EntryInfo 500、Ped 140、Vehicle 110、Building 13000、Object 350、Dummy 2500、ColModel 10150、Task 500、Event 200、TaskAllocator 16、PedAttractor 64 等；`TASK_POOL_SLOT_SIZE`/`EVENT_POOL_SLOT_SIZE` 按最大子类大小分配（`Pools.h:56-62`）。`CPools::Initialise/ShutDown`（`Pools.cpp`）统一创建；`GetPedRef/GetPed`、`GetVehicleRef/GetVehicle`、`GetObjectRef/GetObject` 在句柄与指针间转换（`Pools.h:120-125`）。
- `src/Game/Templates/Pool.h:14-20` 槽位标志字节：最高位 = 空闲，低 7 位 = 复用代际计数；句柄 `GetIndex = (index << 8) + flags`（`:240-244`），`GetAt(index)` 要求 `m_aFlags[index>>8] == (index & 0xff)`（`:217-222`），槽位被复用后旧句柄自动失效——**句柄代际校验的经典实现**。
- 分配策略 `Pool.h:168-185` `New()`：从上次 `m_nFreeIndex` 起环形扫描（而不是维护空闲链表），跨一圈仍无空位返回 NULL；`Delete` 只置空闲位并把 `m_nFreeIndex` 回退到较小索引（`:196-202`），便于局部性/快速复用。
- `Pool.h:115-124` `GetNoOfUsedSpaces` 线性扫描标志位；`SavePool/LoadPool`、`StoreInMem/CopyBackFromMem/RemoveTempMem` 用于存档/临时内存切换（声明见 `Pool.h:40-62`）。

**侵入式链表与节点池**

- `src/Game/Core/PtrList.h:12-57`：`CPtrNode`（`void*` + next）、单链节点、双链节点都重载 `new/delete` 走节点池（实现见 `PtrList.cpp`/`Pools` 初始化）；`CPtrListSingleLink::Add` 头插（`PtrList.h:100-105`），`Remove` **线性遍历**（`:109-125`），双链 `Remove` 同样先线性找到节点（`:134-148`，虽然节点本身有 prev 可 O(1) 摘除，但对外 API 是按值查找）。因此列表越大，增删越贵；但遍历非常紧凑（节点来自池、内存局部性好）。
- `EntryInfoNode.h:13-64`：物理实体在每个重叠扇区里挂着的节点 `CEntryInfoNode { list*, node*, sector*, prev*, next* }` 用侵入式双向链表串起来，实体移动跨扇区时可 O(1) 摘挂；`CPhysical::RemoveAndAdd`（`Physical.cpp:196-272`）先按新包围盒算出扇区范围，再复用/新建 `CEntryInfoNode` 和 `CPtrNodeDoubleLink` 把实体挂到新扇区列表，多余的旧节点删除。`Remove`（`Physical.cpp:173-194`）按节点表摘除。
- `CEntity::Add/Remove`（`Entity.cpp:1040-1183`）：按实体包围盒 `GetBoundRect()` 裁剪到世界半宽 3000（`World.h:34`），遍历所有覆盖扇区（`SECTOR_FROM_COORD(x) = floor(x/50 + 60)`），根据类型插入不同列表：建筑/虚拟体进 `CSector`，车辆/行人/物体进 `CRepeatSector`（16×16 环绕索引），大建筑只进 30×30 的 LOD 扇区列表（`Entity.cpp:1059-1074`）。`LivesInThisNonOverlapSector`（`Entity.cpp:1185-1199`）用包围盒中点扇区判断「归属扇区」，避免重复处理跨扇区实体。
- 移动实体统一链：`CPhysical::AddToMovingList/RemoveFromMovingList`（`Physical.cpp:274-291`）把动态实体挂到 `CWorld::ms_listMovingEntityPtrs`；`World.cpp:1630-1926` `CWorld::Process` 用多趟遍历（更新动画 → 控制 → 被推迟的控制二次处理 → 固定控制逻辑对象 → 碰撞迭代最多 `WORLD_NUM_COLLISION_PASSES = 4` 趟）完成全量更新。这是**按阶段分批遍历同一批实体列表**，便于每个阶段保持缓存热与确定性。

**实体查询与扇区网格**

- `World.h:15-30`：世界划分 `120 × 120` 个 50×50 单位扇区（覆盖 -3000..3000），`30 × 30` 个 200×200 的 LOD 扇区（大建筑/远景），`16 × 16` 个重复扇区（车辆/行人/物体，按 `& 15` 环绕复用）。`ms_aSectors`/`ms_aRepeatSectors`/`ms_aLodPtrLists` 为静态数组（`World.h:176-198`）。
- 去重遍历核心：全局 `uint16 ms_nCurrentScanCode`（`World.h:178`），每次多扇区查询 `CWorld::AdvanceCurrentScanCode()`（`World.h:204-213`，回绕时 `ClearScanCodes` 清零所有实体 scan code，`World.cpp:1985`），遍历实体时检查 `GetScanCode() == GetCurrentScanCode()` 跳过已处理项（如 `World.cpp:2163-2165` `FindObjectsInRangeSectorList`、`streaming.cpp:625-627`、`Renderer.cpp:1105-1107`）。**零分配的查询去重**，避免每次查询建 HashSet。
- `World.cpp:2100-2192` `FindObjectsInRange`：把圆形范围转成扇区包围矩形，逐扇区逐类型列表做平方距离判定，结果写入调用方提供的固定容量数组 `CEntity **ppResults + MaxNum`（不做堆分配）；先到先得，满了计数仍递增但不再写数组。
- 射线/视线：`World.cpp:343-605` `GetIsLineOfSightClear` 与 `:622-880` `ProcessLineOfSight` 用 2D DDA 式（源码用斜率 `DiCo` 逐列计算跨越的 Y 扇区）遍历线段穿过的所有扇区，再对每个扇区的建筑/车辆/行人/物体/虚拟体列表做碰撞测试；`ProcessLineOfSight` 返回最近命中（`fRatio` 局部变量），`GetIsLineOfSightClear` 可提前退出；`ProcessLineOfSightSectorList`（`:951-...`）逐节点测试。`ProcessVerticalLine`（`:1107-...`）只查单个 X/Y 扇区链上的实体。
- 四叉树用于「静态区域资源」而不是动态实体（见 2.1）；动态实体查询用**静态网格 + 类型分表 + 扫描戳**。

### 2.3 LOD 与渲染流水线（渲染特有部分仅作概念参考）

- `Entity.h:62-63,110-116,265-276`：每个实体有 `m_pLod` 父、`numLodChildren`、`numLodChildrenRendered`；`AddLodChildRendered`/`HasLodChildBeenRendered`/`SetLodChildCannotRender` 等用于 LOD 切换判定（远景 LOD 是否可跳过渲染）。
- `Core/Renderer.h:16-19,35-42`：可见实体指针数组固定上限（普通 1000、LOD 1000、超级 LOD 50、离屏但需 PreRender 150），全局计数器；`Renderer.cpp:702-727` `AddEntityToRenderList` 按 `bDistanceFade`/`bDrawLast` 插入排序链表（`VisibilityPlugins::InsertEntityIntoSortedList`），否则按有无 LOD 子节点分别放入可见 LOD/普通数组。
- `Renderer.cpp:121-173` `ConstructRenderList`：清计数 → `ScanWorld` → `ProcessLodRenderLists` → 重置流式使用链；`PreRender()`（`:175-213`）分为 LOD、普通、超级 LOD、离屏四组顺序调用，另有透明排序链表预渲染。
- `Renderer.cpp:613-700` `ScanWorld`：把相机视锥的 5 个点投到地面并变换到扇区坐标，分别以 50 单位扇区网格和 200 单位 LOD 扇区网格调用 `CWorldScan::ScanWorld`（`Renderer/worldscan.cpp:102`，把视锥三角形光栅化为扇区集合并对每个扇区回调 `ScanSectorList`/`ScanBigBuildingList`）。相机移动小且视角变化小时设 `gbCameraStill` 供后续复用判断（`:636-648`）。
- `Renderer.cpp:1067-1164` `ScanSectorList`：对每个扇区先算「优先扇区」= 距相机 <100 单位或位于相机朝向 ±0.36 rad 前向锥内（`:1083-1090`）；遍历 5 类列表，每个实体做 scan code 去重（`Renderer.cpp:1105-1107`）；`SetupEntityVisibility` 返回四态 `ENTITY_INVISIBLE / VISIBLE / OFFSCREEN / STREAM_MODEL`（`Renderer.h:72-78`）；`ENTITY_STREAM_MODEL` 时仅在模型在屏且非高空时请求资源，并把「优先扇区/优先未加载」传播为全局 `m_loadingPriority`，**一旦进入加载优先态就不再请求非优先模型**（`:1113-1129`）。
- `Renderer.cpp:729-841` `SetupMapEntityVisibility`：按模型 `LodDistance` 与淡出长度决定阶段：`LOD_FADE_LENGTH` 内可见；接近 `lodDist` 时进入 `ENTITY_STREAM_MODEL` 预留加载窗口（`dist - (fade + fade + 10) < lodDist`）；LOD 模型被渲染后通过计数抑制子节点渲染（`:779-787`）；离屏但带预渲染特效的实体放进离屏数组（`:1138-1157`）。
- `Renderer.cpp:1251-1313` `RequestObjectsInDirection/RequestObjectsInFrustum`：只是加载请求提前量，同样把视锥映射到扇区回调，不做可见性渲染。
- 遮挡系统：`Renderer/occlusion.h:16-56` 遮挡体用 int16 四分之一米单位与 uint8 旋转角压缩（12 字节）；`occlusion.h:88-115` 限制 1000 个地图遮挡体、40 个室内、28 个激活；`occlusion.cpp:691-...` `ProcessBeforeRendering` **每帧只测 16 个远处遮挡体**（`OCCLUDERS_FAR_AWAY_PER_FRAME`）并迁入近处列表，主动做每帧定额摊销。
- `CWorld::Process` 与渲染分离：`Main.cpp:908-1006` `Idle` 先推进游戏逻辑 `CGame::Process`（其中 `CStreaming::Update` 在第一步 `Game.cpp:499-503`），再 `CRenderer::ConstructRenderList/PreRender`，然后渲染；流式与逻辑在主循环中按阶段固定顺序执行。

### 2.4 任务、时间调度、性能技巧

- **固定步长主循环与计时**：`Core/Timer.h:6-13`：时间步为 1/50 秒（20ms），最大单帧累加 300ms，时间步夹在 0.00001..3.0；`Main.cpp:913` 自旋等 `MIN_FRAME_TIME`；`CTimer::Update/UpdateVariables` 推进 `ms_fTimeStep`、`m_FrameCounter`。`dma.h:93-101` 提供 `EVERY_N_FRAMES(n)` 等按帧分频宏。
- **按帧预算与自适应降载**：
  - `Game.cpp:499-503` 记录 `CStreaming::Update()` 耗时 `millisecondTimer`；`:549-558` 若超过 `GAME_STREAMING_BUSY_TIME`，调用 `CPopulation::Update(false)` 跳过人口生成；`:641-645` 同理跳过随机车辆生成。即**用实测子系统耗时决定后续可选工作是否执行**。
  - `Core/LoadMonitor.h:5-42,44-85` + `LoadMonitor.cpp:42-178`：`g_LoadMonitor` 跟踪 4 类负载（Ped AI 耗时、碰撞耗时、流式请求数、玩家移动速度）；每帧 `BeginFrame/StartTimer/EndTimer/EndFrame` 累计，1 秒采样一次，保留 8 个历史秒的平均值（`:121-145`），按峰值归一化后与阈值 `0.66666/0.33333` 比较输出 `eProcLevelOk/Med/High`（`:161-170`）；支持强制档位；`ForceProcLevel`、`EnableAmbientCrime` 等提供运行时降载/恢复接口（`LoadMonitor.h:75-84`）。本快照没有完整追踪 `GetProcLevel()` 的调用点（部分调用在未反编 asm 中），但该**采样-平滑-分级**的监控器结构本身可迁移。
- **数据布局与分配**：
  - 实体/资源元数据都是紧凑 POD + 静态数组/池（见 2.2）；任务/事件也走固定大小池槽（`Pools.h:56-62`）。
  - `Templates/Store.h:5-20`：`CStore<T,SIZE>` 连续数组 + `m_nextItem` 计数，仅追加遍历 `ForAllItemsUsed`；用于 ModelInfo 等启动期一次性构建的静态表。
  - `Templates/LinkList.h:24-45,101-132`：`CLink` 节点内嵌 `prev/next`，`CLinkList` 预分配定长节点数组并维护「空闲链 + 使用链」；`InsertSorted` 线性插入排序（元素少时足够）；`CStreaming::RenderEntity` 用 `Remove+Insert` 实现使用链的 LRU 移动（`streaming.cpp:2074-2082`）。
  - `Core/PtrList.h`、`EntryInfoNode.h` 等侵入式链表避免小对象堆分配。
- **扫描戳 / 代际戳避免清空集合**：`ms_nCurrentScanCode`（World）+ `AdvanceCurrentScanCode`；池槽位复用计数（Pool flags）。这类「单调递增 stamp」可替代大量每帧重建的 HashSet。
- **事件与任务优先级**：
  - `Event/EventGroup.h:12-45`：每个 ped 的事件组固定容量 `MAX_NUM_EVENTS = 16`；`EventGroup.cpp:187-203` `Reorganise` 压缩移除空槽；`:205-...` `RemoveInvalidEvents` 按 `IsValid(ped)` 清理；`GetHighestPriorityEvent` 遍历比较优先级（脚本事件须严格更高才能抢占，同优先级后入者胜）。
  - `Task/TaskManager.h:15-75`：主任务 5 个优先级槽 + 次任务 6 个槽，固定指针数组；`TaskManager.cpp` `ManageTasks` 取最高优先级任务，找最简叶子任务执行，单次最多循环 `TASKMANAGER_MAX_SIMPLEST_TASK_TRIES = 10` 次防止死循环，再清理子任务链。
- **预热/缓存加速器**：
  - `ModelInfo/ModelInfoAccel.cpp:25-58`：启动加载阶段按调用顺序把 `modelId` 记录到定长数组（`NUM_MODEL_INFO_IDS = 20550`），第一次写文件，后续启动直接读回，把「按名字查模型 ID」的热路径变成顺序读预计算数组。
  - `Collision/ColAccel.h:10-69` + `ColAccel.cpp`：把碰撞/ IPL 的预处理结果（包围盒、模型索引、LOD 动作、IPL/COL 定义）缓存到文件，重载时直接回填，避免重复解析与计算。都是**启动期一次性重计算的持久化缓存**。
- **存档**：`SaveLoad/GenericGameStorage.h:18-20,45-76` 定义 51200 字节工作缓冲区、28 个固定功能块（`BLOCK_SIMPLE_VARIABLES` ... `BLOCK_USER_3DMARKERS`）；`GenericGameStorage_overlap.cpp:47-190` `GenericSave` 每块前写 `"BLOCK"` 标签，所有块写完后追加校验和；`GenericLoad` 逐块校验标签并按块恢复。是「按模块分块 + 标签 + 校验和」的整体快照，不是增量存档，但**块边界清晰、便于按模块独立序列化与容错**。
- **网络**：`Network` 目录只有 5 个文件，`network.cpp` 注释说明原函数代码已丢失，`NetMessages.cpp/NetworkPC.cpp` 为辅助结构；没有可迁移的同步/复制机制。
- **脚本**：SCM 脚本作为流式资源槽（`RESOURCE_ID_SCM`，`Streaming.h:34,255-258`）与 IPL/COL/路径并列管理；`RequestScript/RemoveScript` 走统一流式状态机。没有独立的脚本调度器可借鉴。

---

## 3. qexed r1 现状与瓶颈假设（只读快照）

### 3.1 当前区块/玩家/网络代码地图

| 模块 | 关键文件 | 当前职责 |
|---|---|---|
| 原生 Play 世界状态 | `crates/status/qexed_play_world/src/world.rs`（约 2200+ 行） | `PlayWorld`：玩家会话表、按维度 `HashMap` 区块缓存、单后台工作线程、就绪区块 `Vec`、每玩家广播 `VecDeque`、tick 逻辑、持久化、外部事件桥接调用 |
| 区块数据/序列化 | `nbt_chunk.rs` | `ChunkData { blocks: Vec<u32>, biomes: Vec<u32>, heightmaps: [Vec<i64>;6], dirty }`（`:12-23`）；NBT 解码/编码；`level_chunk_with_light_payload` 适配 |
| 779 编解码 | `codec.rs` | 包 ID/载荷；`level_chunk_with_light_payload`（`:687-783`）逐 section 建调色板并写字节；实体/菜单载荷辅助（`:792+`） |
| 注册表 | `registry.rs` | 解压内嵌 779 注册表为 `Vec<String>` + `HashMap<String,u32>`；`block_state_id/name`、`is_fluid` 等（`:25-36,156-225`） |
| 玩家 | `player.rs` | `PlayerSession`（`:562-582`）：dimension、center、`sent: HashSet<(i32,i32)>`、背包、生存、位置、pending_dig 等；玩家 NBT 读写 |
| 维度/存档目录 | `dimension.rs` | 三维度 + 自定义维度规范化、存档目录映射 |
| 世界生成 | `crates/plugin/qexed_world_plugin/src/lib.rs` | `VanillaChunkSource` 实现 `ChunkSource`：`with_world` 全局 `Mutex<HashMap<String, World>>`（`:223-259`），每次生成持锁调 `World::generate_chunk(_in)`（`:294-299`） |
| 生成管线 | `crates/world/qexed_world/src/lib.rs`、`region.rs`、`chunk/`、`density/`、`material/`、`decoration/` | 数据驱动地形；`World::generate_chunk` 仅地形（含 hook），`World::generate_chunks` 才做 3×3 邻域地形 + 按目标装饰（`lib.rs` `generate_chunks`）；`region.rs` 读写 `.mca` |
| 内核/契约 | `crates/kernel/qexed_kernel/src/{engine.rs,world.rs,schedule.rs,budget.rs,plugin.rs}` | `EngineSlot`/`ChunkSource`/`WorldSource` 契约；6 阶段调度器 `Phase::ALL`、延迟命令队列；每插件 `PluginBudget`（`DEFAULT_TICK_BUDGET_MS=2.0`）；`run_live_tick()` |
| 服务器入口/tick | `crates/plugin/qexed_server/src/main.rs` | 初始化插件、`tokio` 多线程运行时、全局 tick 驱动（`QEXED_TICK_INTERVAL_MS` 默认 50ms，`MissedTickBehavior::Skip`）与每连接 Play 循环解耦 |
| 连接 Play 循环 | `crates/status/qexed_play/src/lib.rs`、`hooks.rs` | 每连接独立 `play_loop`：`tick_interval`（`PlayWorldHooks` 返回 40ms，`hooks.rs:106-108`）驱动 `on_tick`；入站包同步调用 `on_serverbound_reply`；回复帧逐个 `send_raw` 后 `flush`（`:264-277,292-350`） |
| 外部桥接 | `src/external_bridge.rs`、`crates/plugin/qexed_plugin/src/process.rs`、`crates/plugin/qexed_plugin_api/src/bridge.rs` | 通过 `CoreSdk::call_remote` 调进程插件 `dispatch`；JSON `EventBatch/ActionBatch`；进程端单连接串行单在途（`process.rs:42,538-544`） |
| 基准 | `crates/plugin/qexed_bench_plugins/src/main.rs` | `qexed_bench` 场景：zombies/furnaces/redstone/hot-events/registry/tick/empty-tick/plugin-call，输出 avg/p99/JSON 与 `--strict` 门禁；**尚无区块/PlayWorld 场景** |
| 测试 | `crates/status/qexed_play_world/tests/{chunk_streaming.rs,play_world.rs,m22_gameplay.rs,multiworld.rs}` | 流式加载/卸载、编辑后卸载重载、方块破坏放置、多人、维度切换等行为断言 |

### 3.2 具体瓶颈假设（按预期收益排序）

> 以下结论均基于快照源码静态阅读；后续实现 Agent 应先写基准/插桩确认量级再动手。

1. **单次方块编辑触发「全量 NBT 序列化 + 整区文件重写」**（`world.rs:359-391,429-457`）
   - `set_block_in` 改完内存区块后立即同步调用 `persist_chunk_in`；后者在持有全局 `chunks: Mutex<HashMap<dim, HashMap<(cx,cz), ChunkData>>>` 锁的情况下（`world.rs:366-382`）对整个区块 `to_nbt_bytes`（24 个 section、98,304 个方块编码 + 大量 String/HashMap/Tag 分配，`nbt_chunk.rs:241-394`），释放锁后再调 `qexed_world::region::write_chunk`。
   - `region::write_chunk`（`crates/world/qexed_world/src/region.rs:94-143`）每次打开文件、**整文件读入内存**、修改、`set_len` 后**整文件写回并 flush**；`read_chunk`（`:43-63`）也每次整文件读取。每次放置/破坏/命令/插件改方块都做一次 chunk 全量编码 + 整个 `.mca`（最多数 MB）重写，且都在连接处理路径上阻塞，p99 必然随单 chunk 方块数与区域大小放大。
   - 附带：`persist_chunk_in` 在 `chunks` 全局锁内编码；当其他玩家/后台 worker 需要取区块时互相阻塞。
2. **区块编码热路径 O(n·palette) 且每次下发都重新编码**（`codec.rs:687-783`）
   - 每个 section 对 4096 个方块逐个 `distinct_blocks.iter().position(|&v| v == state)`（`:718-725`）线性查重，调色板大时退化为平方级；`Vec` 每 section 分配 `distinct_blocks/block_idx` 与 `distinct_biomes/biome_idx`（`:707-708,736`），并逐块 `registry.is_fluid(state)`（`Vec` 查表，尚可）。每区块 24 sections × 4096 × palette 比较，是明显的 CPU 热点。
   - `cached_chunk_frames`（`world.rs:514-535`）在持有 `chunks` 全局锁时对每个要发送的区块调用 `level_chunk_with_light_payload()`；同一区块被多个玩家看到时重复编码、重复分配。`build_chunk_frame`（`:224-248`）同样锁内编码。并发玩家共享同一区域时锁竞争严重。
3. **区块缓存内存占用偏大且按「条数」而非字节管理**（`nbt_chunk.rs:12-23`、`world.rs:55,841-857`）
   - `ChunkData` 用两个 `Vec<u32>` 存 98,304 个方块和生物群系：单区块约 0.79MB 净负载（另加 `Vec` 头和高度图）；`MAX_DIRTY_CHUNKS = 512` 意味着最多约 **400MB** 区块数据，且只按条数淘汰、在 `update_center_for` 中才触发。
   - 空区块/纯空气 section、纯单一方块 section 都没有压缩表示；缓存里保留的是完整解码数组。`ChunkData` 每次 `from_nbt` 也是先分配两个全量 `Vec<u32>` 再填充（`nbt_chunk.rs:41-42`）。
4. **后台流式调度过于简单：FIFO + 单 worker + 线性去重 + 无取消/优先级**（`world.rs:57-69,190-221,394-403,814-885`）
   - `WorkQueue.queue: VecDeque<(Uuid, String, (i32,i32))>` 按玩家维度分别入队，无优先级（`update_center_for` 按环形顺序入队，`surrounding` 近到远但被 FIFO 保持仅限单个玩家）；`queue.contains(&key)` 线性扫（`:398`），`ready` 是全局 `Vec` 每个玩家每次 `poll_ready_for` 全量 drain/重建（`:767-783`）——O(玩家数 × ready 长度)。
   - 任务 key 含 `uuid`：两个玩家看同一区块会各自生成一次；区块生成在 worker 完成后才在 `poll_ready_for` 检查是否仍在视距。
   - `build_chunk_frame` 在输出前才检查 `surrounding(...).contains(&coord)`（线性扫 `(2r+1)^2`）以及 `already_sent`；玩家快速移动/切维度后旧任务仍会执行完整生成+编码后才被丢弃。
   - 单 worker 串行生成：`VanillaChunkSource` 本身也用全局 `Mutex<HashMap<String, World>>` 串行化所有维度生成（`qexed_world_plugin/lib.rs:223-259`），多核完全用不上；视距 3 时 49 个区块 × 每次地形生成要按核心数排队。
   - `ready`/`queue` 无上限、无背压；`ready_vec` 条目每个含整块编码后 payload（可达成百 KB 级）且 `poll_ready_for` 在 `ready` 锁内 drain 所有玩家条目再重建（`:767-782`）。
   - 双时钟：全局内核 tick 默认 50ms（`qexed_server/src/main.rs` ticker），每连接 Play `on_tick` 由 `qexed_play` 按 40ms 独立驱动（`hooks.rs:106-108`），同一玩家 tick 计数与全局调度不同步，后续做预算/合批需要统一或显式桥接。
5. **流式状态/哈希集合开销**（`player.rs:562-566`、`world.rs:763-766,823-827`）
   - `PlayerSession.sent: HashSet<(i32,i32)>`；每次 `poll_ready_for` 重新构建 `HashSet` 目标集合（每 tick 每玩家）；`update_center_for` 再算一次 `surrounding` + `HashSet`；`unload` 通过集合差再排序；卸载循环内**每块重新锁一次 `chunks`**（`:830-839`）。
   - 视距上限被夹在 0..=3（`world.rs:170`），单玩家目标集最大 49，规模不大，但每 tick/每移动包重复分配 HashSet 与 Vec 属于可消除的常数开销；更重要的是状态机（谁在加载/已发/待卸载/被多玩家共享）没有显式表达。
6. **每玩家广播队列深拷贝与无上限**（`world.rs:98,932-940,1049-1083`）
   - `broadcasts: Mutex<HashMap<Uuid, VecDeque<ReplyFrames>>>`；`broadcast_except_in` 对每个目标玩家 `queue.push_back(frames.to_vec())`——`frames.to_vec()` 深拷贝其中每个 `Vec<u8>` payload（`:1078-1082`）。同 tick 多玩家大范围方块更新/聊天时，内存与拷贝随「事件 × 目标数」放大；队列无上限、无合并（同一 tick 对同一坐标多次更新不合并）。
   - 广播只在 `on_tick_for` 中整体取出；若客户端消费慢，队列持续增长。
   - `broadcast_except_in` 每次广播扫描全部在线玩家做过滤（`:1064-1074`），与视距无关（方块更新发给全维度玩家，即使距离很远）。
7. **外部事件桥接在热路径同步跨进程调用、单事件批、串行单在途**（`world.rs:1003-1008,1223-1236`、`external_bridge.rs:59-84`、`process.rs:456-507,538-544`）
   - `on_tick_for` 每个玩家每 tick 调用一次 `dispatch(ExternalEvent::PlayerTick{tick, player})`；`handle_move_player_for` 每个移动包调用一次 `dispatch(PlayerMove)`；`dispatch` 内部包成单元素 `dispatch_batch` → JSON 序列化 → `core.call_remote` 同步等待响应 → JSON 反序列化。N 个玩家 × 25Hz 就是 25N 次串行跨进程往返/秒，每次包含进程管道写、子进程处理、`recv_timeout`。
   - 进程插件协议规定「单连接串行处理并回显 seq」（`process.rs:42`），`ProcessChunkSource.response` 只在 `Mutex<ClientState>` 内单在途（`:538-544`）；默认请求超时 30s（`DEFAULT_TIMEOUT_MS`，`:89`）。外部插件一慢/挂起，直接阻塞对应玩家 Play tick 甚至整个连接循环，无熔断/丢弃/降级。
   - 即使插件正常，每次 `PlayerMove` 都跨进程也会让玩家移动包处理 p99 受 IPC 支配；且 `handle_move_player_for` 内先锁 `players`、解锁、然后可能再调 `update_center_for`、再序列化 `ExternalPose`、再调 `get_block_in`（会加锁/可能触发生成）→ 大量重复锁与同步 I/O。
8. **区块持久化只保证 `on_exit` 全量刷脏，且没有周期性落盘/版本保护**（`world.rs:982-986,1013-1047`）
   - 除即时写外，`on_exit` 遍历所有维度所有 chunk 找 `dirty`（`chunks` 锁下）后逐块 `persist_chunk_in`（每块又锁一次、全量写文件）。服务器崩溃/强杀会丢自上次编辑后的脏区块？实际上编辑已同步写，所以崩溃丢失窗口小，但代价是每次编辑都极慢；另一方面 `on_exit` 单玩家退出会把**所有玩家所有维度**的脏区块都刷一遍，退出延迟随脏区块数线性放大。
   - `ChunkData.dirty` 在序列化成功即置 false（`world.rs:380`），若 `write_chunk` 失败错误被 `let _ =` 吞掉（`:390`），数据会永久丢失且无告警/重试。`set_block_in` 对写失败无重试。
   - 尚未看到每 tick 自动保存脏区块的路径（除玩家数据 `tick % 100`），与「按需批量落盘」目标不符。
9. **世界生成管线批量效率问题（上下文依赖）**（`crates/world/qexed_world/src/lib.rs` `generate_chunks`、`qexed_world_plugin/lib.rs:283-316`）
   - `World::generate_chunks(targets)`：先把每个目标及其 3×3 邻域加入 `BTreeSet` 去重，生成全部地形；然后对每个目标单独创建 `Region`，把目标 3×3 邻域从 `all` 中 `remove` 出来做装饰，再 `insert` 回去（区域之间反复搬移 `Chunk`，且相邻目标的装饰各做一份 3×3 区域，邻域重复处理）。只在 `generate_chunks_in` 批量调用时生效；批量大小和邻域复用还有优化空间。
   - `PlayWorld::chunk_in` 调 `core.generate_chunk_in` → `VanillaChunkSource::generate_chunk_in` → `World::generate_chunk`（`qexed_world_plugin/lib.rs:294-299`）。按 `qexed_world/src/lib.rs` 模块文档与实现，`World::generate_chunk` 只做地形 + hook，**不执行 `generate_chunks` 中的生物群系特征装饰**。这是**需要向世界模块 owner 确认的行为差异**：当前流式路径下树木/矿石等装饰可能不会出现在自然生成的区块中。
10. **缺少实体权威层/空间索引（现状如实）**
    - 当前 PlayWorld 内没有实体表（无 `EntityRecord`/`HashMap<String, EntityRecord>`）；只有 `PlayerSession` 通过 UUID 存在 `HashMap`，`codec.rs` 已有 `add_entity/remove_entities/teleport_entity/set_entity_data` 载荷构造器（`:916-1005`）但 world.rs 未接入实体同步，玩家移动只更新会话、不向其他玩家广播玩家实体。
    - 因此「实体空间索引/同步范围/移动广播去重」目前是**前瞻设计**而非现状瓶颈；一旦接入 NPC/掉落物/其他玩家实体，应立即按第 6/7 节设计，避免退化成 `HashMap<String, EntityRecord>` 全表线性扫或每移动包全场广播。
11. **观测性缺口**
    - `qexed_play_world` 没有计时/计数（队列深度、生成耗时、编码耗时、锁等待、写盘字节/次数、缓存命中率、广播队列长度、桥接调用数与超时/丢弃数）。`qexed_bench_plugins` 现有场景不覆盖区块流式/编码/持久化/PlayWorld；`PluginBudget`（`budget.rs`）只统计插件系统 tick 耗时，不涵盖 PlayWorld 每连接 tick 路径。没有基线就无法量化优化收益。

### 3.3 快照局限与需确认点

- `world.rs` 等文件在本报告分析期间可能被其他 Worker 并发修改（工作区 `codec.rs`/`registry.rs`/`lib.rs`/`menus.rs` 有未提交改动），本报告引用的行号对应 `HEAD 9c64d6c` 读取到的内容；实现前请以最新代码重新定位符号。
- 未编译、未运行任何测试/基准（任务要求只读分析）；所有性能判断为静态推理，实现 Agent 需先补齐基准与观测再验收。
- GTASA 侧是反编译复原源码，存在空函数/占位/未反编路径（例如 `CStreaming::UpdateMemoryUsed`、`DeleteFarAwayRwObjects` 为空；`Update` 中部分逻辑依赖全局 `TheCamera`/`CRenderer`），我们不能假设每个细节都是完整设计；本报告只抽取在多处代码实际出现、可验证的机制。
- 重点确认项：
  1. `PlayWorld::chunk_in` 走 `World::generate_chunk` 不含装饰，是否符合当前产品预期（若不符合，是正确性问题，应先于性能修复）。
  2. 实体同步是否已有其它任务/分支在推进；若有，本报告实体章节直接作为设计输入对接。
  3. 外部事件插件协议是否允许批量（`EventBatch` 已支持 Vec）以及插件端是否接受「同 tick 多事件合并」；需与插件 owner 对齐行为语义（`PlayerMove` 是否必须逐包可见）。
  4. 存档格式兼容性：能否调整 `.mca` 写入策略（不改变磁盘格式，只改缓存/批处理/扇区分配）以及是否需要 WAL/崩溃恢复保证级别。

---

## 4. 机制对照表（GTASA ↔ qexed r1）

| GTA 机制 | 源码证据 | qexed 对应位置/现状 | 差距与可迁移性 |
|---|---|---|---|
| 统一资源槽 + 状态机 `NOTLOADED/REQUESTED/LOADING/LOADED` + 标志位（DONTDELETE/FORCE_LOAD/PRIORITY_LOAD） | `Renderer/Streaming.h:16-104`；`streaming.cpp:778-840` | `world.rs` 仅有隐式状态（`chunks` 是否存在、`queue`/`inflight`、`ready`、`session.sent`）；无统一 chunk 状态机/优先级/钉住 | **适用（需改造）**：区块是比 GTA 模型更大的单位，但「请求去重、优先级、钉住、取消」同样成立；建议独立设计 `ChunkTicket/ChunkState`，不要照搬资源 ID 区间 |
| 请求链表 + 优先级升级 + 尾部清理无保护请求 | `streaming.cpp:455-476,785-835,1388-1392` | `WorkQueue` FIFO + `HashSet` inflight；无优先级/清理 | **适用（需改造）**：用带 revision/需求戳的优先队列 + 定期压缩；优先加载场景（玩家刚进入视距/传送）可参考 `FORCE_LOAD` 语义 |
| 双通道 + 每批最多 16 个 + 缓冲区预算 + 每帧只推进一两个通道 | `Streaming.h:41-42`；`streaming.cpp:1469-1602,1609-1629` | 单 worker 一次一区块；每 tick `poll_ready` 一次全部下发（无每 tick 字节/数量预算） | **适用（需改造）**：并发/内存模型不同（Rust 线程 + 内存而非 CD 缓冲），但「分帧预算、每 tick 最多处理 N 块/字节」可直接借鉴；CD 寻道排序不适用 |
| 内存计量 + `MakeSpaceFor` + LRU 式使用链 + 按距离/可见性逐出 | `streaming.cpp:2030-2148,2357-2440,2069-2092` | 无内存字节预算；`MAX_DIRTY_CHUNKS=512` 按条数；仅 `update_center` 时淘汰非 sent 且非 dirty 的远块（`world.rs:841-857`）；`on_exit` 只刷不删 | **适用（需改造）**：改为按字节预算 + 观察者引用计数 + 脏块先落盘再驱逐 + 冷热分级；GTA 相机后方/视锥不适合服务端，改用「无玩家在视距内且超过保留时间」 |
| 场景分块资源（IPL/COL）四叉树按点检索 + 前瞻 + `required/loaded/refCount/pinned` | `Buildings/IplStore.h:16-31,653-823`；`Collision/ColStore.cpp:243-388`；`Core/QuadTree.h/.cpp` | `PlayWorld` 只有方块区块；无静态大结构/POI 按位置索引；区块生成点查询走 HashMap | **部分适用**：大型结构/多区块地物、结构定位、按位置查「需加载哪些区域文件」可借鉴四叉树/粗网格 + required 标记；GTA 车辆前瞻可借鉴为**预取**（不能跳过权威数据） |
| 固定扇区网格（120×120×50、16×16 重复、30×30 LOD）+ 每类列表 + 扫描戳去重 | `Core/World.h:15-34,176-213`；`Core/Sector.h:7-29`；`Entity.cpp:1040-1183`；`World.cpp:2100-2192` | 玩家 `sent: HashSet<(i32,i32)>`；每 tick 重建 `surrounding` Vec/HashSet；无区块格索引/共享实体 | **适用（需改造）**：Minecraft 天然有 16×16 chunk 网格，可用固定视距环形数组/bitset + stamp 替代 HashSet 重建；实体接入时用 chunk/cell 网格 + 扫描戳查询 |
| 侵入式指针链表 + 节点池 + 槽位标志/代际句柄 | `Core/PtrList.h:12-148`；`Templates/Pool.h:14-82,168-244`；`Core/EntryInfoNode.h:13-64`；`Templates/LinkList.h:24-139` | 区块/玩家用 `HashMap`/`HashSet`/`VecDeque`；无对象池、无代际句柄；实体未接入 | **适用（思想）**：Rust 无需裸指针链表；迁移「槽位+代际句柄、空闲链/环形分配、代际戳替代清空、固定容量池」用于实体/任务/事件/区块条目管理 |
| 实体引用登记/清理（防悬空） | `Core/references.cpp:43-213`；`Entity.h:252-255` | Rust 所有权天然防悬空；但跨会话/插件 `Uuid` 与未来 `EntityId` 仍需失效机制 | **思想适用**：用带 generation 的强类型 `EntityId`，删除时递增代际；不要移植 `CEntity**` 反向引用表 |
| 移动实体跨扇区增量重挂（`RemoveAndAdd`）+ 全局 moving list 分阶段遍历 | `Physical.cpp:173-291`；`World.cpp:1630-1926` | 玩家位置每移动包更新；区块无「活跃/休眠」集合 | **适用（需改造）**：实体接入时仅当跨 chunk/cell 才重挂索引；用 dirty-entity 集合驱动 tick/同步，避免全表扫描；GTA 物理碰撞多趟不适用 |
| 流式/渲染可见性状态机（stream model 提前量、LOD 距离、优先扇区、加载优先全局门控） | `Core/Renderer.cpp:613-841,1067-1164`；`Renderer.h:16-19,72-78` | 服务端不渲染；`qexed_world` 自己按需生成区块；无实体同步距离/LOD | **部分适用**：视锥/遮挡/相机方向不适用；可迁移「按距离分阶段（可见/预留加载/卸载）+ 全局加载繁忙门控 + 每帧有限请求」到服务端实体同步距离/预取/降频 |
| 遮挡体每帧只处理 16 个（摊销） | `Renderer/occlusion.cpp:691-...`；`occlusion.h:108-109` | `on_tick_for` 每玩家每 tick 全做；`poll_ready` 每次全 drain；`on_exit` 全量刷脏 | **适用（思想）**：把区块落盘、远距离实体重评估、过期任务清理、缓存淘汰分摊到 tick 桶（`tick % N == id % N`），配合每 tick 硬预算 |
| 负载监控：1s 采样、8s 平滑、阈值分级、强制档位 | `Core/LoadMonitor.h:5-85`；`LoadMonitor.cpp:42-178`；`Game.cpp:549-558` | 内核 `PluginBudget` 只记插件 tick 毫秒/热事件计数（`budget.rs`）；PlayWorld 无指标 | **适用（需改造）**：监控对象改为流式队列/生成耗时/落盘/桥接排队/每连接 tick；分级用于动态视距、实体 tick 降频、每 tick 下发预算，而不是 GTA 的 Ped AI/人口开关 |
| 启动期预计算缓存（模型名→ID、碰撞/IPL 预处理） | `ModelInfo/ModelInfoAccel.cpp:25-58`；`Collision/ColAccel.h:10-69` | 注册表每次启动解压 gzip 并建 `HashMap`；无区块/NBT 预计算缓存 | **适用（需改造）**：可缓存区块 section 调色板编码、方块状态名/属性解析、结构/生物群系快速索引；收益中等，放在 P2 |
| 模块分块存档（块标签 + 工作缓冲 + 校验和） | `SaveLoad/GenericGameStorage.h:18-20,45-76`；`GenericGameStorage_overlap.cpp:47-190` | 整区块 NBT 整块 zlib 写入 `.mca`；无增量/校验/批次 | **部分适用**：Minecraft `.mca` 格式不能改；可借鉴「固定大小写缓冲、批量提交、校验/版本、按模块独立失败不拖垮整体」以及 `ColAccel` 的冷热分离缓存 |
| 事件组容量上限 + 优先级 + 失效清理；Task 优先级槽 + 重试上限 | `Event/EventGroup.h:12-45`；`EventGroup.cpp:187-...`；`Task/TaskManager.h:15-75`；`TaskManager.cpp` `ManageTasks` | 每玩家 `VecDeque<ReplyFrames>` 无界无合并；外部事件单事件跨进程；无事件优先级 | **适用（思想）**：出站队列/外部事件队列设置容量、优先/丢弃策略、同 tick 合并、超时重试上限与熔断；事件系统本身不移植 ped AI |
| 网络/同步机制 | `Network/network.cpp`（仅注释与 GUID）；`NetworkPC.cpp` 等仅少量辅助 | 无参考价值 | **不适用**：本仓库没有可用的联机同步实现 |
| 流式脚本资源（SCM 槽） | `Streaming.h:34,255-258`；`streaming.cpp:875-881` | 无脚本引擎 | **不适用**：仅说明统一资源流式管理可扩展到插件/脚本资源 |
| RenderWare/clump/atomic、物理碰撞、任务树、车辆/行人区域流式、SA 存档格式 | `Core/Renderer.cpp`、`Collision/*`、`Task/*`、`Peds/Population.cpp`、`SaveLoad/*` | 方块服务器无渲染/物理引擎/载具系统 | **不适用**：只提取上述思想，不移植实现与数据布局 |

---

## 5. 明确不适合直接移植到 Minecraft 服务端的 GTA 特性

以下内容属于 **GTA 渲染/单机客户端/2004 年光盘主机环境特有**，或与 Minecraft 权威服务端模型冲突，**不要直接搬**：

1. **RenderWare 3.6 / `RpClump` / `RpAtomic` / `RwFrame` / 材质与 TXD 管线**：`streaming.cpp:962-1221` `ConvertBufferToObject`、`Entity.cpp:336-538` `CreateRwObject/DeleteRwObject`、`RwStuff/VisibilityPlugins.*`、`ClumpModelInfo` 等。Minecraft 客户端自行渲染，服务端只需维护权威方块/实体状态与协议载荷。
2. **视锥裁剪、遮挡体（`COccluder/CActiveOccluder`）、cull zone、隧道渲染开关、LOD 模型切换与淡出距离**（`Core/Renderer.cpp:613-841`、`Renderer/occlusion.*`、`Renderer/zonecull.h`、`worldscan.cpp`）：服务端没有相机视锥和渲染帧，也不应基于视锥决定权威区块/实体是否下发；最多把「距离分阶段」用于实体同步优先级与低频更新。
3. **GTA 物理与碰撞求解**（`Collision/*`、`Physical.cpp` 碰撞迭代、`CWorld::ProcessCollision`、爆炸/车辆动力学）：Minecraft 方块/实体物理完全不同，不需要 `ProcessLineOfSight` 级精确碰撞查询；只可借鉴其「网格 + 扫描戳 + 分阶段遍历 + 有界结果数组」查询形态。
4. **Ped AI / 任务树 / 事件组实现**（`Task/*`、`Peds/*`、`Event/*`）：业务规则完全不同；仅借鉴「优先级槽 + 上限 + 失效清理 + 重试上限 + 固定容量」的队列治理思想。
5. **CD-ROM 流式细节**：`GetNextFileOnCd` 按物理扇区位置挑选模型、`CdStream*` 双缓冲、`STRFLAG_ONHARDDRIVE/READFROMHD`、LFS 大文件分帧、DVD 双层判断（`streaming.cpp:1397-1453`）：服务器磁盘/SSD/内存随机访问成本模型不同，不需要扇区寻道排序与 CD 同步。
6. **按区域/帮派/车辆/行人/广播电台的模型配额与人口流式**（`StreamVehiclesAndPeds*`、`StreamZoneModels*`、`CPopulation`）：没有对应实体体系，接入实体后只需通用的按类型/距离配额。
7. **32 位裸指针、虚表、手工内存布局、`CEntity**` 引用表、字节匹配所需的 `// FAKEMATCH`/寄存器注释**：不要移植到 Rust；用所有权/句柄/代际与安全抽象实现等价语义。
8. **GTA 存档块格式（`BLOCK` 标签、28 块、固定工作缓冲）**：Minecraft 存档必须保持 Anvil `.mca` + 26.4.1 NBT/DataVersion 5141 兼容；只借鉴分块/校验/批处理思想。
9. **网络代码**：本仓库 `src/Game/Network/network.cpp` 明确注释原代码已丢失，无同步机制可参考。

---

## 6. 优先优化路线图（P0 / P1 / P2）

> 排序依据：预期收益 / 实现成本 / 风险。所有设计均为原创描述，受 GTA 机制启发处已注明「受其启发，独立重新设计」，不复制 GPL 代码。
>
> 实施纪律：每个 P0/P1 项先补**行为测试 + 基准/计数基线**；改动保持 `chunk_streaming.rs`/`play_world.rs`/`codec.rs` 现有断言与字节级 golden 测试通过；需要改公开 API 时保留兼容包装。

### P0-1 区块编辑持久化：异步批处理 + 区域文件缓存（最高收益）

- **要解决的问题**：每次 `set_block_in` 同步全量序列化 NBT + 整文件重写 `.mca`（`world.rs:359-391,429-457`、`region.rs:43-143`），并且序列化在全局 `chunks` 锁内；`write_chunk` 失败被吞。导致放置/破坏/挖掘完成/插件改方块 p99 抖动、锁竞争、磁盘写放大（写 1 个方块可能重写数 MB 区域文件）。
- **借鉴概念（受 GTA 启发，独立重新设计）**：
  - GTA 把「内存中的已加载状态」与「何时写回/何时清理」分开：资源可钉住（`DONTDELETE` 等）、数据库由使用链与显式保存驱动，而不是每次改内存都同步落盘（`Streaming.h:16-26`；`GenericGameStorage_overlap.cpp:47-190` 的块缓冲写出、`savegame_overlay.cpp` 的按块保存）；`CColAccel`/`ModelInfoAccel` 把可重算结果一次性缓存到文件减少重复计算。对应到 qexed：**修改只改内存 + 标脏（记录版本/时间），由独立持久化调度器按时间/大小合并，批量写区域文件；磁盘句柄与索引常驻，避免整文件读写**。
- **原创 Rust 设计草图**：
  - 数据：
    - `struct DirtyChunk { key: ChunkKey, version: u64, dirty_since: Instant, attempts: u8 }`；
    - `ChunkStore` 内每块记录 `version`、`persisted_version`、`viewers: ViewerBitset/SmallVec<PlayerId>`、`last_used_tick`、`encoded: Option<Arc<[u8]>>`、`encoded_version`（配合 P0-2/P0-3）。
    - `PersistenceQueue`：`BTreeMap<(Instant, ChunkKey), ()>` 或按 tick 分桶的 `Vec<Vec<ChunkKey>>`，同一 `ChunkKey` 多次编辑只在队列中保留一次（用 `dirty_since` 更新）。
    - `RegionCache`：`HashMap<(DimId, rx, rz), Arc<Mutex<RegionFile>>>`；`RegionFile` 持有 `File`、`header: [u8; 8192]`/解析出的 `(sector, count)` 表与空闲扇区 bit/区间索引；写单个 chunk 只追加新扇区或就地覆盖旧槽，**只写 4KB 对齐的扇区范围 + 头表**，不再整文件读写。头表更新可先写数据扇区再写头（简单顺序保证），定期 `sync_data`。
  - 流程：
    1. `set_block_in`：仅在 `ChunkStore` 内修改 `ChunkData`（或 section 索引），递增 `version`，若首次变脏把 `key` 入 `PersistenceQueue`（O(1)），**立即返回**；不调用编码/写盘。
    2. `PersistenceScheduler`（独立后台线程，低优先级；或复用的后台池中的串行写线程）：每 `flush_interval`（默认 1–2s，可配）或脏队列达到阈值时，按 key 取出：在短锁内检查 `version > persisted_version`，克隆/快照所需数据（或持每块独立 `Arc<Mutex<ChunkData>>` 取出编码副本，避免全局 map 锁）；**锁外**将 `ChunkData` 编码为 NBT 字节；再入 `RegionCache` 对应文件写扇区；成功后更新 `persisted_version`。
    3. 失败：不置 `persisted_version`，记录错误日志与指标，指数退避重试（上限如 30s）；连续失败报警；`on_exit`/关服/维度切换只触发一次「flush 指定 key 或全部未落盘脏块」，不逐块加锁扫描所有维度；关停路径同步等待写线程完成（带超时告警）。
    4. 兼容模式：环境变量/配置 `strict_sync` 保留同步写（用于数据安全要求高或测试对比），默认走异步批处理。
  - 预期写放大：同一 tick 内同区块 N 次编辑合并为 1 次编码 + 1 次扇区写；不同区块编辑合并为对同一 `RegionFile` 的连续追加写与一次 flush。
- **目标 qexed 文件**：`crates/status/qexed_play_world/src/world.rs`（`set_block_in`/`persist_chunk_in`/`on_exit`/新持久化模块）、`crates/world/qexed_world/src/region.rs`（新增带缓存的 `RegionWriter`/`RegionHandle` API，保留原 `read_chunk/write_chunk` 兼容）、`crates/status/qexed_play_world/src/nbt_chunk.rs`（编码入口配合快照）。
- **验收测试/基准**：
  - 现有测试：`cargo test -p qexed_play_world --test chunk_streaming --test play_world` 全过；新增测试：同区块 1000 次 `set_block_in` 后尚未 flush 时文件未变（非 strict 模式），显式 flush/退出后重新加载 `.mca` 内容一致；跨 tick 同区块 5 次编辑只触发 1 次编码/写（用计数包装或 `PersistStats` 断言）；`write_chunk` 原测试（`region.rs` 的 `region_roundtrip_returns_original_nbt_bytes`）保持通过。
  - 基准（新增 `qexed_bench` 场景或 `#[ignore]` 性能测试）：`block-edit-persist`：批量 10k 次单方块编辑（分布 1/10/100 个区块），记录每次调用的 p50/p99、flush 总耗时、写盘字节数、编码次数；目标：编辑调用 p99 从当前全量写级别降到 < 1ms（不含首块生成），10k 次编辑编码次数 ≤ 编辑区块数 × 1.2，写盘字节 ≤ 编码后大小 × (1 + 区域头开销)。具体数值需实测基线后定。
- **风险与回退**：
  - 进程崩溃丢失最近 `flush_interval` 内的编辑（需在文档/配置明确；严格模式可回退同步写）。
  - 区域文件并发：同一 region 由多个线程写需 `Mutex<RegionFile>` 串行；多进程同时写同一世界不在支持范围。
  - 回退策略：保留原同步路径实现并可用配置开关切回（`QEXED_CHUNK_PERSIST=sync|batched`），先跑影子计数对比编码/写入结果一致。

### P0-2 区块流式调度：优先级 / 全局去重 / 取消 / 分帧下发

- **要解决的问题**：`world.rs:57-69,190-248,394-403,514-535,755-885` 的 FIFO 单 worker、按玩家重复任务、线性 `contains`、锁内编码、每 tick 全量 drain `ready`、`poll_ready` 每 tick 重建目标 `HashSet`、无优先级/取消/发送预算。
- **借鉴概念（受 GTA 启发，独立重新设计）**：
  - GTA 流式请求是「每资源一个状态槽 + 标志位去重 + 优先请求抢占 + 每帧只推进有限通道/模型数 + 请求列表清理 + 使用链 LRU 淘汰」（`Streaming.h:58-104,311-341`；`streaming.cpp:455-476,778-840,1222-1602,1635-1691`）。我们将其抽象为**以区块 key 为中心的需求表（ticket 表）+ 每玩家视距需求戳 + 有界并发 worker + 每 tick 下发预算 + 编码缓存**，不照搬其链表/资源 ID 布局。
- **原创 Rust 设计草图**：
  - 类型：
    ```rust
    struct ChunkKey { dim: DimId /* u16 interned */, x: i32, z: i32 }
    enum ChunkPhase { Queued { priority: u32, seq: u64 }, Generating, Ready { version: u64 }, Loaded { version: u64 } }
    struct ChunkEntry {
        phase: ChunkPhase,
        data: Option<ChunkData>,      // 或 Arc<ChunkData>
        encoded: Option<Arc<[u8]>>,   // 预编码 level_chunk_with_light 载荷
        encoded_version: u64,
        version: u64,
        dirty_since: Option<Instant>,
        viewers: SmallVec<[PlayerId; 4]>,  // 当前需要此区块的玩家（视距内且未 sent？或已 sent 也算引用）
        last_used_tick: u64,
        persisted_version: u64,
    }
    struct ViewState {
        center: (i32, i32),
        dim: DimId,
        radius: i32,
        // 固定视距方形：索引 (dx+r, dz+r) -> 0/1 状态；radius<=3 时仅 49 格
        // 若 radius 更大用 bitset Vec<u64>；避免 HashSet
        sent: GridFlags,      // 已发送给该玩家
        queued_or_loading: GridFlags,
        interest_rev: u64,    // 需 recalculation 时的 stamp
    }
    struct TicketQueue { heap: BinaryHeap<Reverse<(u32 /*priority*/, u64 /*seq*/, ChunkKey)>>, by_key: HashMap<ChunkKey, TicketState> }
    ```
  - 调度不变量：
    - **全局去重**：同一 `ChunkKey` 只有一个 ticket/一次生成；多玩家需要时聚合在 `ChunkEntry.viewers`；优先级取「最紧迫订阅者」。
    - **需求戳（stamp）**：玩家 center/dim 变化时 `interest_rev += 1`；推进 ticket 时用玩家当前 `interest_rev` 与包围盒检查是否仍需要，过期 ticket 直接丢弃/降级，不必同步删除堆内元素（延迟清理，类似 GTA scan code/请求清理，但独立设计）。
    - **优先级**：`priority = chebyshev_dist_to_nearest_viewer * 16 + kind_weight`（玩家刚传送/出生点前几块可提升；已缓存只读盘的可先于需要生成的高优先处理，可拆两条通道：磁盘读取通道 vs 地形生成通道，各自限额，对应 GTA 双通道分工但用 Rust 队列 + `tokio/thread` 实现）。
    - **分帧下发**：`poll_ready_for` 不再扫描全局 `ready`；worker 完成后把 `ChunkKey` 放入每玩家小型 `delivered_ok` 队列（或按 `owner_view` 标记），主线程在每玩家 tick 最多取 `max_chunks_per_tick`（默认 2–4，可配）且总字节 ≤ `max_bytes_per_tick`（如 1MB）的已就绪区块，组装 `CHUNK_BATCH_START ... FINISHED`；超出的留到下 tick。`sent` 在真正下发时置位。
    - **取消**：worker 取任务前与 `chunk_in` 真正的重 I/O/生成前各检查一次 key 是否仍被需要；玩家离开/切维度时，把该玩家从 `viewers` 移除，无 viewer 的未完成 ticket 在出队时跳过；已生成但无 viewer 的区块进入普通 LRU 缓存（可保留一小段时间）。
    - **编码缓存与锁外工作**：worker 生成 `ChunkData` 后（或首次需要下发时）在**不持全局 map 锁**的情况下编码为 `Arc<[u8]>`；`ChunkEntry.encoded_version == version` 时命中，发给客户端时直接复用（短期 `ReplyFrames` 是 `Vec<u8>` 需要 clone；见 P1-4 将其升级为共享 `Bytes/Arc<[u8]>`）。`set_block_in` 改方块时使 `encoded=None` 并递增 version。
    - **卸载/缓存**：`update_center_for` 只比较新旧视距方形的环形差集（`O(perimeter)`，radius=3 时最多 6/12 块，不必 `surrounding` 全量 + HashSet）；对移出视野的区块发送 `FORGET_LEVEL_CHUNK`（按旧代码语义从远到近），同时从 `viewers` 移除；**当无任何玩家引用且非 dirty（或已落盘）时**才从内存缓存删除；观察者仍在的其他玩家不受影响（修复当前一个玩家离开可能删掉共享缓存的问题）。淘汰按字节预算 + LRU/clock（见 P1-1）。
  - 后台并发：先保持单 worker（风险最低），把队列/优先级/取消/编码缓存/分帧下发落地并配基准；并发地形生成依赖 P1-1 移除 `VanillaChunkSource` 全局锁后再开多 worker。
- **目标 qexed 文件**：`crates/status/qexed_play_world/src/world.rs`（重写 `WorkQueue`/`ready`/`poll_ready_for`/`update_center_for`/`build_chunk_frame` 内部，保持公有方法签名与现有测试语义）、`crates/status/qexed_play_world/src/player.rs`（`PlayerSession.sent` 可替换为紧凑 `GridFlags`，但测试读取 `sent_chunks_for` 返回集合需保持）
- **验收测试/基准**：
  - 现有 `chunk_streaming.rs` 全部断言（spawn 9 块、移动卸载/加载集合、batch count、`sent_chunks` 状态、同区块无帧、dirty 保留）必须通过。
  - 新增测试：`two_players_same_view_generate_each_chunk_once`（自定义计数 `ChunkSource`）；`rapid_center_changes_skip_stale_generation`（移动 10 次后只生成最终视距需求的区块，允许边界已完成块，断言生成次数上限）；`per_tick_delivery_budget`（视距 3 时 `poll_ready` 每次返回区块数 ≤ 预算，多 tick 后最终全部送达且 batch 标记正确）；`unload_keeps_chunk_for_other_viewer`。
  - 基准：新增 `chunk-stream` 场景：FastChunkSource + 视距 3，连续移动 100 次，测量每次 `update_center_for` p99、每次 `poll_ready_for` p99、总生成次数、编码次数（应 ≈ 新区块数，不随玩家数倍增）；`cargo test -p qexed_play_world` 现有测试耗时不应显著上升。
- **风险与回退**：
  - 客户端对 `FORGET_LEVEL_CHUNK` / `SET_CHUNK_CACHE_CENTER` / batch 顺序敏感：保持「先 FORGET、再 SET_CENTER、再批量 level_chunk + FINISHED」的现有顺序；用 `QEXED_PLAY_WORLD_DUMP_DIR` golden dump 对比改动前后帧序列（除时序分帧外字节一致）。
  - 优先级/延迟下发不能导致进服或传送卡在缺少出生区块：出生路径 `spawn_frames_with` 同步缓存帧逻辑保留；只改后台队列部分。
  - 回退：保留 `QEXED_PLAY_STREAM=legacy` 布尔开关走旧实现一个版本周期。

### P0-3 区块紧凑表示与编码热路径（内存 + CPU）

- **要解决的问题**：`ChunkData` 每块两个 `Vec<u32>`（约 0.79MB，512 块约 400MB）；`codec.rs:687-783` 每 section 调色板 O(n·palette) 查重 + 每次发送重新编码 + 大量小分配；`set_block` 每次全量重算 256 列高度图（`nbt_chunk.rs:176-223`）。
- **借鉴概念（受 GTA 启发，独立重新设计）**：GTA 对静态模型/世界数据使用紧凑定长结构、紧凑 `CStreamingInfo` 槽位与共享缓存，且有 `CColAccel` 预计算缓存减少重复计算（`Streaming.h:68-104`；`ColAccel.h:10-69`）。qexed 对应做法是**按 Minecraft 自身 section 结构做稀疏/调色板紧凑存储**（不是抄 GTA 数据布局），并把「编码结果」缓存到区块版本上。
- **原创 Rust 设计草图**：
  - 存储：
    ```rust
    struct Section {
        // 优化常见情况：全空气/全同态 用 Uniform(u32) 零数据；否则调色板 + 每格 8/16 位索引，或当全局状态数 <= u16::MAX 直接存 u16
        kind: SectionKind, // Uniform(u32) | Paletted { palette: Box<[u32]>, indices: Box<[u16]> }
    }
    struct BiomeSection { /* 同上，生物群系种类少可用 u8 palette 索引，全同态 Uniform */ }
    pub struct ChunkData {
        pub x: i32, pub z: i32,
        sections: Box<[Section; SECTION_COUNT]>, // 24 个
        biomes: Box<[BiomeSection; SECTION_COUNT]>,
        heightmaps: [Vec<i64>; 6],
        pub dirty: bool,
        version: u64,
        // 不长期持有 encoded，放 ChunkEntry 里（P0-2）或这里 Option<Arc<[u8]>> + version
    }
    ```
    仍保留 `blocks()` 之类访问器/按需线性化，避免一次性构造 `Vec<u32>`；`block(x,y,z)`/`set_block` 直接走 section + 局部偏移（用现有 `chunk_index` 换算 (sec, idx)）；`set_block` 后仅重算该列 `(x,z)` 的 3 个高度图值（从改动 y 向下/向上找最高非空气，最多 384 步 × 3 值，无需遍历 256 列与 3 次 `Vec` 分配），并更新对应列的位打包 word（原位修改 `heightmaps[ordinal][col_word]`）。
  - 编码：
    - `EncodeScratch { distinct: Vec<u32>, idx: Vec<u16>, section_buf: Vec<u8>, out: Vec<u8> }` 在 worker/线程局部复用；每 section 调色板用**小直接映射缓存**（如 64 槽数组 `[(u32,u16);64]`，hash `state * 0x9E3779B1 >> 26`，冲突回退短线性扫描 `distinct`）实现期望 O(1)、零堆分配查重；`non_air`/`fluid_count` 在同一遍统计（`Registry::is_fluid` 已是 O(1) 数组索引）。
    - 全同态 section 直接跳过 4096 次循环（uniform 常见：空气、石头等），编码只写调色板/无数据或全量索引；NBT `to_nbt` 同样复用该结构，避免 `HashMap` 每 section 建表（可选优化）。
    - 预编码：`ChunkEntry.encoded: Option<Arc<[u8]>>` + `encoded_version == version` 命中；方块改动失效；多玩家共享。`static_light_data()` 是每帧常量，可 `OnceLock<Arc<[u8]>>` 缓存再拼接，减少重复构造（`codec.rs:652,781`）。
  - 兼容：`level_chunk_with_light_payload` 输出必须**逐字节不变**（现有 `codec.rs` 单元测试与 golden probe 是护栏）；`ChunkPacketInput` 可保留原切片接口供测试，另加 `encode_chunk(&ChunkData, &mut scratch)` 快速路径。
- **目标 qexed 文件**：`nbt_chunk.rs`、`codec.rs`、`world.rs`（`ChunkData` 使用点）、`registry.rs`（可选 `fluid_states` 已是 `Vec<bool>`；无需改）、`player.rs`（玩家数据读写不受影响）。
- **验收测试/基准**：
  - 先加 golden 测试：对固定种子/固定区块数据（含多种方块、水、空 section、单一方块 section）比较旧实现与新实现编码输出字节完全一致（`QEXED_PLAY_WORLD_DUMP_DIR` 或单测 hex hash）；`cargo test -p qexed_play_world codec` 全部通过。
  - 内存测试：构造 512 个典型区块，`std::mem::size_of`/容量统计（或测试内估算）对比旧表示：目标「典型地形」区块数据从 ~0.79MB 降到 ≤ ~0.2MB（视方块状态种类，palette + 索引 + 空 section 省略；全量 u16 时 0.2MB 上限也要明确），512 块从 ~400MB 降到 ≤ ~100MB 量级（实际值实测记录）。
  - 基准：`chunk-encode`：对 64 个典型区块重复编码 100 次，记录 avg/p99 ns/块 与分配次数（可先改用 scratch 后 `Vec` 分配为 0）；目标相对基线至少 3–5× 提升（先测基线再定严格阈值）。
- **风险与回退**：
  - 存储结构改动面大，易引入索引 bug：以现有 `nbt_chunk`/`codec`/`play_world` 测试与随机 roundtrip 属性测试兜底（随机 set_block 后逐块读写、encode/decode NBT 一致）。
  - 先落地编码 O(n) + 高度图增量 + 预编码（低风险），再替换 `ChunkData` 内存布局（中风险，独立提交可回滚）。
  - 玩家地形生成代码（`qexed_world::chunk::Chunk`）与 `ChunkData` 是两个类型，注意别混改；只改 `qexed_play_world` 的 `ChunkData`。

### P0-4 外部事件桥接：批量、异步与背压

- **要解决的问题**：热路径同步跨进程单事件调用（`world.rs:1003-1008,1223-1236`；`external_bridge.rs:59-84`；`process.rs:42,456-507,538-544`），每玩家每 tick + 每移动包一次 IPC；插件慢/挂起会阻塞玩家 tick；无批量/合并/丢弃/熔断计数。
- **借鉴概念（受 GTA 启发，独立重新设计）**：GTA 用固定容量事件组（`MAX_NUM_EVENTS=16`）、优先级比较与失效清理来治理每个实体的事件洪泛（`Event/EventGroup.h:12-45`、`EventGroup.cpp:187-...`），并在流式繁忙时主动跳过非关键工作（`Game.cpp:549-558`）。服务端外部桥接应把跨进程调用当作**冷路径批处理**（`qexed_sdk_core/src/remote.rs` 文档本身也要求 remote service 不用于逐实体/逐方块/每 tick 热路径），在 tick 边界聚合、单飞异步发送、有界队列与熔断。
- **原创 Rust 设计草图**：
  - `EventOutbox`（进程内，`Mutex<OutboxState>` 只做 O(1) 入队，无 I/O）：
    ```rust
    struct OutboxState {
        // 合并策略：同一玩家的 PlayerTick 只保留最新；PlayerMove 保留最新 pose（可配置逐包/合并）
        tick_events: HashMap<PlayerId, ExternalPlayer>,
        moves: HashMap<PlayerId, (ExternalPose /*previous*/, ExternalPlayer /*当前*/, String /*block_name*/)>,
        ordered: VecDeque<PendingEvent>, // 其它有顺序语义的事件（触发/交互/离开等）
        bytes_est: usize,
        dropped: u64,
    }
    ```
    入队容量双阈值（事件数如 4096、估算字节如 1MB）；满时按策略丢弃：优先合并/丢最旧 `PlayerMove`、保留 `PlayerTick`/离开/方块事件，并累计 `dropped`。
  - `BridgeWorker` 独立线程（每进程一个）：每 `flush_interval`（默认 1 个全局 tick = 50ms，或事件数 ≥ 64 / 字节 ≥ 64KB 提前唤醒）把 outbox 快照成一个 `EventBatch`，通过 `core.call_remote(service, DISPATCH_METHOD, payload)` 发送；**任何时刻最多 1 个在途请求**；结果放到 `ActionInbox`（每玩家/全局 VecDeque）由下一次 `on_tick_for` 取走应用。`on_tick_for` 与 `handle_move_player_for` 永不直接 `call_remote`。
  - 熔断/降级：连续失败或超时（可配 `QEXED_BRIDGE_TIMEOUT_MS`，默认从 30s 调到如 200–500ms 对事件批而言足够）后进入退避（1s → 2s → 5s → 30s 上限），期间只累计 `dropped`/日志限频，不阻塞 tick；恢复后自动尝试。失败批次可选择放回（有界）或丢弃并计数（建议移动合并事件丢弃，关键事件保留重试 1–2 次）。
  - 协议：`EventBatch`/`ActionBatch` 已是批量契约；先保持 JSON 兼容（插件无需改动），后续可协商二进制编码（bincode/postcard）降低序列化开销；`dispatch` 单事件 API 保留给冷路径/测试，内部改为走 outbox 或直接批（由调用点区分）。
  - `on_tick_for` 中的 `PlayerTick` 不再每玩家单独发：由 server/PlayWorld 每 tick 扫描在线玩家生成一次批量 `PlayerTick` 入队（或在各玩家 tick 中只入队，worker 合并）。`ActionInbox` 应用仍按 UUID 归属，保证动作作用到正确玩家。
- **目标 qexed 文件**：`crates/status/qexed_play_world/src/world.rs`（移除热路径 `dispatch` 调用，改为 outbox/inbox）、`crates/status/qexed_play_world/src/external_bridge.rs`（保留 API 兼容，新增队列/worker 管理）、新增 `event_outbox.rs`、`crates/plugin/qexed_plugin/src/process.rs`（超时/错误可观测，默认超时策略核对）、`crates/plugin/qexed_plugin_api/src/bridge.rs`（如需新增批量/顺序字段）。
- **验收测试/基准**：
  - 单测：outbox 合并/容量丢弃计数正确、到期 flush 触发一次 call_remote、失败退避不阻塞（mock `RemoteService` 返回 Err/延迟）；`apply_external_actions` 语义原测试保持；`has_sink()==false` 时零开销路径不变。
  - 集成/基准：mock 远程服务耗时 2ms，20 玩家 × 25Hz 模拟 1000 tick：`on_tick_for` p99 应从「约 2ms/次或随跨进程串行放大」降到 < 0.2ms（只入队/取 inbox），RPC 调用次数从 ~500/s 降到 ≤ 25/s（每 tick 1 批），批内事件数符合预期，无界增长被容量限制。
- **风险与回退**：
  - 语义变化：事件从「实时每包」变为「每 tick 合并」，插件若依赖每个移动包会被影响；提供配置 `QEXED_BRIDGE_MODE=sync|batched`（默认评估后决定，保守可先默认 batched 仅合并 tick 与同 tick 移动，保留事件顺序字段）并与插件 owner 对齐。
  - 动作延迟 1 tick（≤50ms）：可接受；若插件要求同步返回动作（如传送）可保留显式 `dispatch_sync` 供非热路径使用。
  - 回退：环境变量开关回到旧同步路径。

### P1-1 并发地形生成与批量管线

- **要解决的问题**：`VanillaChunkSource::with_world` 持全局 `Mutex<HashMap<String, World>>` 串行所有生成（`qexed_world_plugin/lib.rs:223-259`）；`World::generate_chunks` 邻域重复计算与 `Chunk` 搬移（`qexed_world/src/lib.rs`）；单 worker 吃不满多核；单块流式路径只走 `generate_chunk`（待确认装饰缺失问题）。
- **借鉴概念（受 GTA 启发，独立重新设计）**：GTA 的流式读取是双通道并行 + 每批 16 个资源打包，且 `LoadScene` 用明确定义的批量顺序预热（`streaming.cpp:1469-1629,1752-1803`）；我们抽象为**按维度的生成通道 + 有序批处理**。
- **原创 Rust 设计草图**：
  - `VanillaChunkSource`：每个维度独立生成器池。`World` 内部可变状态（`generator`、`compile` 等）按线程隔离：`struct DimensionGen { seed, preset, dim, data: &'static VanillaData, parsed: Arc<ParsedDensityFunctions>, lanes: Mutex<Vec<WorldLane>> }`，worker 从 `lanes` 取出一个独占 `World` 使用完毕归还（对象池，避免每次建规则编译）。或者更彻底：把生成所需的编译后不可变配置 `Arc<CompiledTerrain>` 与每次调用的可变 scratch 分离（视 `qexed_world` 内部结构改造量决定，先做 lane 池）。
  - 批量：若 `ChunkSource::generate_chunks_in` 接收一批（按优先级取出的相邻 key），尽量一次调用 `World::generate_chunks` 并让返回结果按 key 分发；优化 `generate_chunks` 内邻域装饰：对目标集合求并集 + 邻域，区域按共享邻域分块处理/避免 `remove/insert` 反复搬运，或先对邻域做一次地形缓存 `HashMap<(i32,i32), Chunk>`（已有 `all`），装饰时用 `&Chunk` 借用 + 只对目标写回，避免把邻域搬进 `Region` 再搬出（`Region` 需要 `HashMap` 所有权时可用 `Arc<Chunk>`/直接索引）。
  - 单块路径：确认产品语义后决定流式生成是否走 `generate_chunks(&[key])`（代价：每块 3×3 邻域地形+装饰，CPU 放大 9×但结果与原版一致）或缓存邻域地形/已装饰区块复用；建议在 worker 批量阶段按玩家视距一次申请多个 key 给 `generate_chunks`，摊薄邻域成本。
- **目标文件**：`crates/plugin/qexed_world_plugin/src/lib.rs`、`crates/world/qexed_world/src/lib.rs`（`World::generate_chunks` 邻域复用）、`crates/kernel/qexed_kernel/src/engine.rs`（可考虑 `generate_chunks_in` 默认/调用约定不变）。
- **验收测试/基准**：
  - 行为：对比 `generate_chunks` 修改前后相同 seed/targets 返回区块 NBT 逐字节一致（或关键字段 hash 一致）；`qexed_world_plugin/tests/vanilla_world.rs` 通过。
  - 基准：`chunk-generate`（真实原版数据，目标 9 块/49 块）：单线程 vs 2/4 lane 吞吐；邻域重复生成次数计数（插桩/统计）应随批量接近「并集大小」而非「目标数×9」；单块延迟 p99 不退化超过 X%。
- **风险与回退**：`World` 生成器内存占用随 lane 数 × 每维度增长（需上限/按需创建）；多线程确定性必须保证（同 seed+坐标输出一致，用差分测试）；先用开关 `QEXED_GEN_LANES=1` 默认保守，测试稳定后放开。

### P1-2 区块缓存生命周期与字节预算

- **要解决的问题**：`MAX_DIRTY_CHUNKS=512` 按条数、无字节预算、驱逐只在 `update_center_for` 中某个玩家维度触发、共享观察者未计数、dirty 区块因码数超限可能被误删？当前驱逐只删 `!sent` 且允许 dirty 被删（`world.rs:850-854` 条件仅 `!session.sent.contains(&key)`，dirty 块超限时也可能被驱逐，导致未落盘修改丢失！这是一个正确性风险点，需修复）。
- **借鉴概念（受 GTA 启发，独立重新设计）**：GTA 流式以字节计量 `ms_memoryUsed/ms_memoryAvailable`，删除时先释放实例再释放模型并跳过被钉住/正在使用项（`streaming.cpp:2030-2148`）；用使用链近似 LRU。我们按**字节预算 + 观察者引用 + 脏块钉住 + 时钟/LRU** 重写缓存策略。
- **原创 Rust 设计草图**：
  - `ChunkStore` 全局统一（所有维度一个表，key 含 `DimId`），每块统计 `heap_bytes`（由紧凑表示实际容量计算，含索引/调色板/编码缓存可选不计或单列）；总预算 `QEXED_CHUNK_CACHE_MB`（默认如 128/256MB，按部署内存配置）。
  - 元数据：`viewers: SmallVec<[PlayerId;4]>`、`pinned_dirty: bool`（`persisted_version < version`）、`last_used_tick`；维护近似 LRU 的 `VecDeque<ChunkKey>` + 每块 `lru_stamp: u64` 惰性失效（类似使用链但用戳避免 O(n) 删除；扫描时跳过 stamp 不匹配项）。
  - 淘汰流程（在安全点执行，比如每 tick 末尾或独立维护任务，每次最多驱逐 K 块避免卡顿）：仅当 `total_bytes > budget` 时循环：从 LRU 尾部找 `!pinned_dirty && viewers.is_empty()` 的块移除（若 `encoded` 缓存单独计入可优先清 encoded 降内存）；若找不到可淘汰块，记录超预算告警/临时提高上限而非死循环。`dirty` 块先入持久化队列，落盘成功后才可被淘汰（与 P0-1 协作）。卸载玩家时仅移除 viewer，不直接删块。
- **目标文件**：`world.rs`（缓存字段、淘汰逻辑、`update_center_for` 移除逻辑）、`nbt_chunk.rs`（`heap_bytes` 估算）。
- **验收测试/基准**：单测构造预算很小的 store（限制 4 个区块/固定字节），验证超限只淘汰无 viewer 且非脏块、dirty 块被落盘后才淘汰、观察者离开/返回不丢数据不重复生成；基准：`chunk-store` 随机访问 10 万个 key（命中/未命中混合）记录命中率、淘汰数、锁等待；内存统计断言 ≤ 预算 + 单块上界。
- **风险与回退**：预算太小导致抖动（频繁淘汰重生成）——指标中记录 evict/reload 率，默认预算给足；可通过配置关闭淘汰保留旧行为。

### P1-3 实体权威层、空间索引与同步范围（前瞻，接入实体时立即采用）

- **要解决的问题**：当前无实体表（只有 PlayerSession）；未来加入 NPC / 掉落物 / 其他玩家实体时，若采用 `HashMap<String, EntityRecord>` + 每次全场广播/查重，会立刻成为热点；玩家移动目前不向其他玩家同步。
- **借鉴概念（受 GTA 启发，独立重新设计）**：GTA 用固定扇区网格 + 每类型列表 + 扫描戳去重做范围查询（`World.h:15-34,176-213`；`World.cpp:2100-2192`），实体跨扇区才增量重挂（`Physical.cpp:196-272`），全局 moving list 分阶段处理（`World.cpp:1630-1780`），池句柄带代际（`Pool.h:14-20,217-222,240-244`）。qexed 可抽象为「**槽位实体表 + 区块格空间索引 + 每玩家兴趣集差量同步 + 每 tick 合并广播**」，全部用原创 Rust 结构。
- **原创 Rust 设计草图**：
  - 实体表：`EntityStore { slots: Vec<Option<EntityRecord>>, free: Vec<u32>, generations: Vec<u32> }`，`EntityId(u32 index, u32 gen)` 或打包 `u64`；`EntityRecord { id, kind: EntityKind, dim: DimId, pos: [f64;3], vel, yaw, pitch, chunk_cell: CellKey, dirty: DirtyMask, last_sync_tick, owner: Option<PlayerId> }`；热字段放 `Vec`/SoA（位置、cell、维、类型、dirty 掩码）便于顺序遍历与缓存友好；冷数据（名字、属性、背包、AI）分开存放或 `Box`。
  - 空间索引：`CellKey { dim: DimId, cx: i32, cz: i32 }`（16×16 或 2×2 chunk 归并，半径查询按实体尺寸多覆盖 cell）；`HashMap<CellKey, SmallVec<[EntityId;8]>>` 或粗网格数组；实体移动仅在 `chunk_cell` 变化时摘挂（O(1)/Vec swap-remove），不必每包重挂。查询半径/视距时遍历覆盖 cell 并去重（可用每实体 `scan_stamp: u32` 对比当前查询戳，避免 HashSet）。
  - 每玩家兴趣集：`ViewState.tracked: HashSet<EntityId>`（玩家实体规模小，可接受；后续热点可改有序 Vec/位集）；每次玩家 center 变化或每 N tick 复核：候选来自其视距覆盖 cells 的实体；进入范围→发送 `add_entity` 并加入 tracked；离开/实体删除/切维度→发送 `remove_entities` 并移除。可按实体类型/距离上限做优先级截断（类似 GTA 可见列表上限思想，独立实现优先级：距离近、玩家/NPC、最近有更新优先）。
  - 移动广播去重：实体 tick 产生位置/朝向变化时只置 `dirty` 并记录 `version += 1`；每全局/每玩家 tick 汇总阶段，遍历 dirty 实体，通过 cell 索引反查或广播到 `tracked` 包含它的玩家：每玩家每 tick 对同一实体最多发一条 `teleport_entity`（或相对移动包），内容取该 tick 最终状态；静止实体不发包。距离降频：实体距玩家 > `near_radius` 时每 2/4 tick 同步一次或降低朝向更新频率（权威状态不变，只降客户端平滑频率）。远端实体冻结/休眠（超出 simulation distance 不 tick，仅保留存储）。
  - 玩家自身同步：玩家移动包先更新 session，再标记该玩家对应实体的 dirty 由上述机制批量同步给其他玩家（而不是每移动包直接广播），避免高频包放大。
- **目标文件**：新增 `crates/status/qexed_play_world/src/entity/{mod.rs,store.rs,spatial.rs,sync.rs}`；`world.rs` 集成；`codec.rs` 复用已有 `add_entity_payload/remove_entities_payload/teleport_entity_payload/set_entity_data_payload`（`codec.rs:916-1005`）。
- **验收测试/基准**：单测 1000 实体跨 20×20 cell 移动/查询，验证索引与结果一致、跨 cell 才重挂（计数）；两名玩家视距内进入/离开实体只各收一次 add/remove；实体一 tick 内移动 10 次只对每玩家发 1 条最终位置；基准 `entity-sync`：1000 实体、20 玩家、200 tick 模拟，统计 tick p99、每 tick 广播包数/字节、索引更新次数；目标线性/近常数随实体与玩家规模，不出现全场扫描。
- **风险与回退**：实体同步协议时序与 MC 客户端 tick 插值需测试（传送包是否接受大 delta、朝向字段）；先以功能开关接入，小规模实体（掉落物/玩家）验证后再扩大 NPC；空间索引查询去重 stamp 需处理 u32 回绕（清零 stamp）。

### P1-4 每玩家出站队列与共享帧负载

- **要解决的问题**：`broadcasts: HashMap<Uuid, VecDeque<ReplyFrames>>` 深拷贝 payload 到每个玩家（`world.rs:1049-1083`），无容量/丢弃/合并；`send_play_frames` 逐帧 `await send_raw` + 每 tick `flush`（`qexed_play/src/lib.rs:264-277,329-330`）在大量区块帧时可能多次 await 导致发送慢；全维度广播不按视距过滤。
- **借鉴概念（受 GTA 启发，独立重新设计）**：GTA 事件组有固定容量与优先级/失效清理（`EventGroup.h:12-45`）；流式渲染列表用定长数组分批（`Renderer.h:16-19`）。qexed 用**共享不可变负载 + 每玩家有界出站队列 + 合并 + 视距过滤**。
- **原创 Rust 设计草图**：
  - 帧负载类型从 `Vec<u8>` 升级为 `bytes::Bytes` 或 `Arc<[u8]>`（`ReplyFrames = Vec<(&'static str, FrameBytes)>`），广播一次构造、多目标共享引用零拷贝；`send_play_frames` 尽量一次写入多个帧后再 flush（`PacketSink` 若有批量接口则批写），减少 await 次数。
  - `PlayerOutbox { queue: VecDeque<OutboundItem>, bytes: usize, max_bytes/max_items }`；广播入队前检查目标玩家是否在该维度且「事件源位置」在其关注范围内（方块更新可按源 chunk 与玩家视距/缓存半径判断；聊天仍全局）；入队超限时策略：优先合并同 tick 同坐标 `block_update`（用 `(dim,x,y,z)->最新 state` 小表替换队列旧项，或延迟到 tick 末统一发最终值），其次丢弃最旧低优先级（如重复方块更新），保留聊天/生命值等关键帧，记录计数。
  - 每 tick 发送预算（字节/帧数）与 `poll_ready` 区块预算共享总出站预算，避免一次 tick 向慢客户端灌 49 个区块导致发送阻塞；超出预算留到下一 tick。
- **目标文件**：`world.rs`（`broadcasts`、`broadcast_except_in`）、`crates/status/qexed_play/src/lib.rs`/`hooks.rs`（`ReplyFrames` 类型若改需同步转译层；可先阶段 1 只改队列容量与合并、仍用 Vec clone，阶段 2 再换负载类型）、`crates/status/qexed_play_world/src/codec.rs`（帧构造可返回共享 Bytes）。
- **验收测试/基准**：同一 tick 对同一坐标破坏/放置 10 次，目标玩家只收到最终值 1 条（或符合协议要求的合并序列）；慢消费者/离线队列不超上限（单测构造容量小）；广播 1 个方块更新到 20 玩家只分配 1 份 payload（若换共享类型，用 `Arc::ptr_eq`/分配计数测试）；基准 `outbox-fanout`：20 玩家、每 tick 100 次方块更新，内存/耗时对比。
- **风险与回退**：协议帧类型改动波及 `qexed_play`/`qexed_translate`；先不改类型，仅做队列上限 + 合并 + 视距过滤（独立可回滚），共享负载作为后续小范围重构。

### P2-1 对象池 / 槽位代际句柄 / 复用模式

- **要解决的问题**：未来实体、临时任务、事件、编码缓冲若大量走 `HashMap<String,...>`/每次分配会碎片化且缓存不友好。
- **借鉴概念（受 GTA 启发，独立重新设计）**：GTA 槽位标志位（空闲+代际）与句柄校验（`Pool.h:14-20,217-222,240-244`）、预分配空闲链（`LinkList.h:69-78,101-132`）、固定容量池（`Pools.h:29-52`）。Rust 中无需复刻侵入式指针链表，可用 `Slab` 风格。
- **原创 Rust 设计草图**：`struct SlotPool<T> { slots: Vec<Slot<T>>, free_head: u32, generation: ... }`、`enum Slot<T> { Free { next: u32 }, Used { value: T, generation: u32 } }`；`Handle { index: u32, generation: u32 }`，`get/remove` 校验 generation；`Vec` 预分配容量避免增长；线程局部 `EncodeScratch`/`Vec<u8>` 复用池；任务/事件队列固定容量 + 满时策略（对齐内核 `PluginBudget`）。
- **目标文件**：新增通用小模块（放 `qexed_play_world` 或 `qexed_kernel` 合适位置，需评估公共 crate 边界）；实体模块（P1-3）直接使用。
- **验收测试**：句柄复用后旧句柄失效、O(1) 增删、容量满不 panic 返回 None/错误；微基准对比 `HashMap<String, T>` 插入/查询/删除吞吐。
- **风险**：过早抽象；仅当 P1-3 实体或其它热点确认需要时落地，不单独为优化而优化。

### P2-2 自适应负载监控与降载

- **要解决的问题**：缺少运行时过载保护/自适应调节；玩家视距、实体 tick、流式预算都是静态的。
- **借鉴概念（受 GTA 启发，独立重新设计）**：GTA `CLoadMonitor` 1s 采样 + 8s 历史平均 + 归一化阈值分级（`LoadMonitor.h:29-42`；`LoadMonitor.cpp:64-178`），以及 `Game.cpp:549-558` 按子系统耗时跳过非关键工作。qexed 可做服务端级「tick 预算监控器」：监控每阶段耗时、流式队列深度/延迟、落盘延迟、桥接延迟，输出 degrade 等级，在持续超预算时降低非关键工作（如远处实体 tick 降频、减少每 tick 区块下发预算、拉长脏块 flush 间隔），恢复后渐进回升；**不降低权威正确性**（不丢方块编辑/不跳缓存）。
- **目标文件**：`crates/kernel/qexed_kernel/src/budget.rs`（从每插件扩展到服务级采样结构或新增 `telemetry.rs`）、`qexed_server` tick loop、`qexed_play_world` 消费等级；RCON `tps` 扩展/日志导出。
- **验收测试**：模拟慢 tick/慢桥接时等级按阈值升级、恢复后降级；状态机单测；基准显示无过载时开销 < 0.1ms/tick。
- **风险**：抖动/误判——使用平滑与滞回（升级快、恢复慢），默认仅观测不自动降载，配置开启。

### P2-3 启动/预计算缓存与注册表热路径

- **要解决的问题**：注册表每次启动 gzip 解析建 `HashMap<String,u32>`（可接受，启动期）；区块 NBT 编码中 `block_palette_entry` 每次按字符串 `split_once('[')`+建 `HashMap`（`nbt_chunk.rs:263-281`），名称解析与属性构造重复；`ChunkData::from_nbt` 每次解析调色板名称做 `block_state_id` 哈希查找（`nbt_chunk.rs:67-75`）。
- **借鉴概念（受 GTA 启发，独立重新设计）**：`CModelInfoAccelerator` 把热查询结果持久化为紧凑索引数组（`ModelInfoAccel.cpp:25-58`）；`CColAccel` 缓存预处理结果（`ColAccel.h:10-69`）。qexed 可在启动时预计算**方块状态 ID 的 NBT 调色板条目/名称缓存**（`Vec<OnceLock<...>>` 或按 id 索引的懒缓存）、生物群系名称缓存；启动时可选构建 chunk 区域索引缓存（若后续需要按区域快速查找）。注意协议 DataVersion 变更时失效。
- **目标文件**：`registry.rs`（新增按 id 缓存的调色板 Tag 构造/名称 Arc 共享）、`nbt_chunk.rs`（复用缓存）；`qexed_nbt` 序列化可选优化（超出本范围）。
- **验收测试**：NBT 编码输出逐字节不变；`from_nbt`/`to_nbt` roundtrip 基准提升（`nbt-encode` 场景）。
- **风险**：缓存生命周期与内存小；注意线程安全（`OnceLock`/预构建只读表）。

### P2-4 观测性与基准门禁（建议最先做一部分）

见第 7 节专题⑦。没有指标与基准，P0/P1 无法验收；建议在 P0 开始前先落地最小计数结构 + 基准骨架。

---

## 7. 重点专题设计草案

### ① 区块流式加载 / 优先级 / 预算 / 卸载与内存上限

**目标**：任一时刻系统有明确不变量：每个所需区块最多一个加载任务；玩家移动只增减环形差分；每 tick 工作量有硬上限；内存不超过字节预算；脏数据不因淘汰丢失。

**状态机**（每个 `ChunkKey`）：
```
Absent ──need(viewer)──▶ Queued(priority, seq)
Queued ──worker pop & still needed──▶ Generating
Queued ──stale (no viewer)──▶ Absent（或若磁盘/缓存已有则直接 Ready）
Generating ──done──▶ Ready(data, version) ──viewer send──▶ Loaded(data, version, viewers)
Loaded ──viewer leaves──▶ (viewers empty) ──▶ Cached（可留在 LRU 缓存，不主动广播）
Cached ──over budget & clean & no viewer──▶ Absent（先落盘 dirty 才能进入这一步）
任意 ──set_block──▶ data.version++、encoded 失效、入持久化队列
```

**每玩家视距**：`radius ≤ R` 的方形没有“中心外扩环”概念之外的复杂空间：center 变化 `(dx,dz)` 时：
- 离开列/行：对每个移出格，如果 `sent` 则发 `FORGET`，从 viewers 移除；
- 进入列/行：加入 `need` 队列按优先级；若已 `Ready/Cached` 则直接进本 tick 下发预算；否则入全局 ticket；
- 若 center 变化很大（传送/切维度）：旧集合整体卸载（保持旧代码“先远离中心优先卸载”的帧顺序以兼容客户端），新集合按「离新中心由近及远」批量加入。切维度把旧维度 viewer 移除、发送旧维度 forget（按现有测试语义）。

**优先级函数**（可配置）：
`prio = base_dist(min_cheb_dist_to_any_viewer) + urgency_weight(kind)`：
- 出生/传送后的首批（服务端可标记 `urgent`）权重高于普通；
- 磁盘读取命中（`.mca`）可走单独读取通道，不必等待地形生成队列；
- 地形生成任务若覆盖多个目标，可批量化降低邻域重复开销（P1-1）。

**预算**：
- 每 tick 发送：每玩家最多 `M_chunks` 块且最多 `B_bytes`；超出的 `Ready` 留待后续 tick（记录积压）。
- 每 tick 后台完成入队：worker 线程不受 tick 直接约束，但限制同时保留的 `Ready` 未发送数量（防止玩家 AFK/慢连接积压），超过则对该玩家降速或暂停新任务（背压）。
- 执行预算与 `PluginBudget`（每插件 tick 预算）分开：PlayWorld 有自身 per-tick 计时与日志，必要时在超时后跳过非关键维护（缓存淘汰/远实体 tick），**不跳过**方块编辑响应/玩家区块必要帧。

**卸载与内存**：见 P1-2。验收重点：多玩家共享区块只生成一次、共享引用计数正确、dirty 不被淘汰丢弃。

### ② 区块存储与脏数据增量持久化 / 批量序列化

**分层**：
1. **权威内存数据**：`ChunkStore`（紧凑 section 表示，P0-3）。
2. **脏集**：每个区块 `version: u64` 单调递增；`persisted_version` 记录已落盘版本；`dirty_since`。`set_block` 仅更新数据/version/高度图列/失效预编码，并把 key 放入 per-dimension `DirtySet`（`HashSet<ChunkKey>` 或时间轮桶）。
3. **快照与编码**：持久化线程按批次（每 `flush_interval` 或脏数阈值）取 dirty keys；对每个 key：短锁读取 `(version, 小数据快照)`：小改动用「记录变更方块列表」还是整块编码？两种模式：
   - 简单稳妥版：克隆区块紧凑表示（P0-3 后约几十~200KB 拷贝）或 `Arc<ChunkData>` 写时复制（`set_block` 触发 `Arc::make_mut`，读路径可无锁持 Arc），编码完全在锁外；成功写出后回写 `persisted_version`（仅当仍等于编码版本；若期间又有编辑则保持 dirty 等待下轮）。
   - 进阶版（可选，复杂度高）：为高频单方块编辑记录 `pending_edits: SmallVec<[(lx,ly,lz,state); N]>`，落盘时只把 edits 应用到磁盘侧缓存的区块 NBT/或读取原块 patch 后重编码；**必须小心 section 调色板变化与高度图**，建议先做整块批量编码（写放大受 flush 合并控制已足够），编辑日志仅作未来优化。
4. **写 `.mca`**：`RegionHandle` 缓存每 region 的打开文件、8KB 头表与扇区分配表；写单个 chunk：zlib 压缩（可在编码线程并行压缩多块）→ 如旧槽位足够则原地覆盖（写该槽位扇区 + 若大小变化更新头），否则在文件末尾追加新扇区并更新头；更新 timestamp 表；只 `write_all` 相关扇区与头表，不读整文件；写入顺序：先写扇区数据，再写头表 entry，最后按需 `flush`/`sync_data`（批量 flush 降低 fsync 成本）。损坏/旧格式兼容：保留 `read_chunk` 整文件读路径用于冷加载，或同样用缓存读但首次建立头索引。
5. **生命周期**：`on_exit` 只触发针对该玩家无关全局的「请求 flush」；进程关停时 `PersistenceScheduler::shutdown(deadline)` 排空队列；周期性（如每 5s）检查最老 `dirty_since` 并触发 flush，限制崩溃丢失窗口（可配 1–5s）。
6. **失败与观测**：所有 IO 错误记录日志（限频）+ 指标 `persist_errors/backlog/dirty_age_max`；失败保留 dirty 重试并退避；**绝不静默吞错**（修复当前 `let _ = write_chunk`）。

**批量序列化**：编码线程由同一持久化/编码 worker 池做，避免每个 `persist_chunk_in` 调用各自阻塞；若多个区块同属一个 region，先把它们的 NBT 压缩结果收集，再在一个 `RegionHandle` 锁内连续写入并一次 flush。对 `to_nbt` 的 `HashMap` 构造可复用 P0-3 的 section 表示与缓存调色板 Tag。

### ③ 实体空间索引 / 同步范围 / 移动广播去重

见 P1-3 设计。补充数据流图：

```
ServerboundMovePlayer -> update PlayerSession pos (authoritative)
                         mark player entity dirty (version++)
每 tick（全局或每玩家桶）:
  for dirty entities:
      compute cell change -> update spatial index (if changed)
      for viewer in viewers_in_range(entity)  // 由 tracked 反查或 cell->players 索引
          if viewer.view_distance/dim 合格且 entity within tracked range:
              accumulate latest transform per (viewer, entity)
  对每个 (viewer, entity) 最多发 1 条 teleport/move；若本 tick 内多次变化只发最终
  对进入/离开范围的实体发 add/remove（批量合并 remove_entities 列表）
```

- 同步范围建议独立于区块视距：`entity_view_chunks = min(view_radius, E)`，`simulation_chunks = S`（超出 S 不 tick，仅保留/冻结），`track_chunks` 只覆盖活跃实体。
- 广播去重：全 tick 合并 + 每 entity 版本号；不要再在移动包处理里直接调用跨进程/广播；玩家移动广播走同一套 dirty 实体同步。
- 与区块卸载协同：区块卸载/玩家切维度时先移除该维度 tracked 实体并批量 `remove_entities`。

### ④ 跨进程事件与批量边界 / 背压

**职责边界**：服务端内核/PlayWorld 只负责「产生事件到有界 outbox」和「从 inbox 取动作应用」；进程通信、JSON/二进制编解码、超时/重启全部收敛在专用 `BridgeWorker` + 现有 `ProcessChunkSource`/`RemoteService` 传输层。设计约束：
- 热路径（`on_tick_for`、`handle_move_player_for`、方块破坏/放置、区块下发）**禁止**调用任何跨进程接口（同步或等待结果）；仅做 O(1) 入队。
- 批量边界：默认按全局 tick（40–50ms）聚合；`PlayerTick` 每玩家合并为最新；`PlayerMove` 按玩家合并（保留 previous/最新 current，或可配保留有序移动列表，上限 K 条后合并）；关键事件（`PlayerJoin/Leave`、方块编辑、聊天交互）保持 FIFO 顺序不合并，但受总队列容量保护。
- 背压/过载策略（固定优先级，保证可预测）：
  1. 合并移动、合并 tick；
  2. 队列超过软上限：丢弃最旧的已合并 `PlayerMove`（计数），保留关键事件；
  3. 超过硬上限：丢弃新非关键事件并计数；绝不阻塞 tick；
  4. 传输失败/超时：熔断退避（指数上限如 30s），恢复后只继续发送新事件，不积压无限重试；记录 `bridge_unavailable` 日志限频。
- 观测：`outbox_depth`, `outbox_bytes`, `dropped_total`, `rpc_ok/err/timeout`, `rpc_latency_p50/p99`, `inbox_actions_applied`, `circuit_open_count`。
- 协议演进展望：`EventBatch`/`ActionBatch` 增加版本字段或 `Vec<u8>` 二进制编码，保持旧 JSON 兼容；批量大小按字节切分（如每批 ≤ 256KB）。

### ⑤ 内存池 / 对象复用 / 缓存友好遍历

- **原则**：热路径零散分配最小化；同类数据连续存放；容器按 ID/索引而非字符串；固定容量队列带明确满策略；临时缓冲复用。
- **具体做法**：
  1. **区块**：紧凑 section 表示（P0-3）；`ChunkKey` 用紧凑 `u64` 打包（dim id、cx、cz）作为 HashMap key（避免 `String` 维度名比较/哈希）；`HashMap` 使用快速哈希器（评估引入 `rustc-hash`/`ahash` 等 MIT/Apache 依赖，或先用简单 FNV/FxHasher 内联实现避免新依赖），对 `Uuid` 等已固定键可保留 std。
  2. **玩家视距**：用固定方形 `Vec<u8>`/bitset 替代 `HashSet<(i32,i32)>`；`sent_chunks_for` 等公开 API 测试用集合可按需转换。
  3. **实体**：槽位池 + 代际 Handle（P2-1）；SoA 存放热字段（pos/vel/dim/cell/type/dirty 位），依次遍历全部实体做 tick 时连续读；空间索引 cell 列表用 `SmallVec`/扁平 `Vec<EntityId>`；查询去重 stamp 字段。
  4. **帧/事件**：共享不可变负载（`Bytes`/`Arc<[u8]>`）减少深拷贝；payload 构造中复用线程局部 `Vec<u8>` 或 `BytesMut`；批量编码。
  5. **锁粒度**：全局 `chunks` map 锁只做查找/插入/元数据更新；序列化、编码、生成、写盘、`sleep`、跨进程调用绝不在锁内执行。按块独立锁或 RwLock 读多写少可进一步降低竞争（注意锁顺序避免死锁）。
  6. **遍历/摊销**：热循环用 `Vec` 连续数据；按 tick 分桶（`tick % N == id % N`）处理缓存淘汰、脏块检查、远实体重评估、过期 ticket 清理；避免在每个玩家 tick 中重复全局扫描（当前 `poll_ready_for` 扫全部 ready、`on_exit` 扫全部 chunk 即反面教材）。

### ⑥ LOD / 实体可见性裁剪在方块服务器上的适配

- **先划清边界**：GTA 的 LOD 距离/模型切换、视锥 `CWorldScan`、遮挡体、cull zone、相机前向优先扇区、远裁剪面都建立在**单机渲染管线**上（`Renderer.cpp:613-700,729-841`；`occlusion.h`）。Minecraft 是客户端渲染、服务端权威：服务端不应基于“玩家看哪里/视锥/遮挡”决定实体或区块的权威存在；客户端只需要正确的区块与实体状态。
- **可借鉴的服务器侧对应概念（原创）**：
  1. **距离分阶段（Interest tiers）**：以玩家为中心的分层——`Near`（完整频率：实体每 tick 同步、AI 每 tick）/`Mid`（每 2–4 tick 同步与 tick）/`Far`（仅低频位置同步或冻结、不 tick 模拟）/`Out`（移除 tracked，区块卸载）。对应 GTA 的 `lodDist` 分段与 `ENTITY_STREAM_MODEL` 加载预留窗口，但由服务端距离与预算驱动。
  2. **加载预留 / 提前量**：玩家移动方向可做**预取**（类似 `ColStore` 车辆前瞻 `COLSTORE_VEHICLE_LOOKAHEAD` 与 `IplStore.cpp:685-688`）——提前排队前方区块（低优先级），但绝不跳过当前视距内权威区块的下发；预取只影响队列顺序和缓存命中。
  3. **优先级扇区**：GTA 用相机前向 ±0.36 做优先加载（`Renderer.cpp:1083-1090`）；服务端只能用**玩家朝向**做弱优先级提示（例如传送/移动方向前方的新区块提前），不能用来跳过其他方向区块，也不能用于实体可见性判定（避免利用视角做“隐身”/不同步）。
  4. **配额与截断**：可见列表有上限（`Renderer.h:16-19`）；服务端对每玩家 tracked 实体设上限与优先级（距离、类型、最近更新），超限时优先不追踪最远/最不重要实体，并向客户端发 remove；绝不静默丢关键实体（玩家/战斗相关优先）。
  5. **大对象/跨区块结构**：GTA 用 30×30 的 LOD 扇区列表单独管理大建筑（`Entity.cpp:1059-1074`、`Renderer.cpp:1166-1217`）；方块服务器可对跨区块大型结构/POI 使用更粗网格（如 region 8×8 chunks）建索引，避免每次按 16×16 chunk 重复扫描，并可在玩家接近时预取相关结构部件（类似 IPL/COL 的 `required` 标记）。
  6. **每帧有限工作**：GTA 遮挡体每帧仅处理 16 个（`occlusion.cpp:691-...`）；服务端把远实体重评估/同步全量扫描按 tick 分片与预算约束，避免单 tick 尖峰。
- **不建议的**：不要把 GTA 的“相机看不见就卸载/不渲染”搬到服务端来删除实体或区块；不要在服务端计算视锥/遮挡来裁剪实体同步（成本高且语义错误）；不要假设客户端会按距离自行丢弃实体——服务端仍需在离开同步范围时显式发 `remove_entities`。

### ⑦ 观测性与性能基准

**最小指标集**（建议在 `qexed_play_world` 新增轻量 `Metrics`（原子计数/直方图近似）并通过日志周期打印 + RCON/服务接口暴露；避免每操作打日志）：
- 流式：`chunk_requests_total`、`chunk_generate_total`、`chunk_cache_hits`、`chunk_evicts`、`queue_depth`、`ready_depth`、单任务生成耗时 p50/p95/p99（可用简单环形采样）、`gen_cancelled`、`chunks_sent_total/bytes_total`、`delivery_deferred`、`encode_cache_hit/miss`。
- 缓存/内存：`cached_chunks`、`cached_bytes_estimate`、`dirty_chunks`、`budget_bytes`、`lru_evicts`。
- 持久化：`persist_queue_depth`、`dirty_age_max_ms`、`region_writes_total`、`region_bytes_written`、`nbt_encode_duration`、`persist_errors`、`persist_retries`。
- 桥接：`bridge_outbox_depth/bytes`、`bridge_dropped`、`bridge_rpc_calls`、`bridge_rpc_latency`、`bridge_errors/timeouts`、`circuit_open`。
- 每连接 tick：`play_tick_duration`（attach to hooks/on_tick 计时）、`outbox_depth/client`、`frames_sent/bytes`。
- 锁竞争（可选）：关键 Mutex 等待时间采样或 `try_lock` 失败计数（低开销，用于验证锁外工作）。

**基准接入方式（复用现有 `qexed_bench` 模式）**：
- `crates/plugin/qexed_bench_plugins/src/main.rs` 已有 `ScenarioResult`（记录每次耗时、计算 avg/p99、可选 `strict_limit_ms`、`--json` 输出）与 `--strict` 门禁；建议新增场景（保持命令行风格一致）：
  1. `chunk-encode`：构造多组典型区块数据（全空气、单一方块、多调色板、含流体），每块重复编码 N 次，输出 ns/块、p99；`strict` 设宽松门禁。分「旧/新」两组对照需先在改动前记录基线（写入报告或测试常量注释）。
  2. `chunk-stream`：用内存 `ChunkSource`（可参考测试 `FastChunkSource` 生成最小 NBT），模拟单/多玩家视距 3 连续移动 100 步、每 tick poll，输出每次移动/poll 的 p99、区块生成次数、编码次数、送达区块数；校验 `generated == unique needed chunks`（全局去重）。
  3. `block-edit-persist`：临时目录世界，批量 set_block/flush，输出每编辑 p99、编码次数、写盘字节、flush 总耗时；测试结束清理目录。
  4. `external-bridge`：mock `RemoteService`（内存实现，支持注入延迟/错误），N 玩家 × T tick，输出 `on_tick_for` p99、RPC 次数/批大小、丢弃/熔断行为。
  5. `entity-sync`（实体接入后）：M 实体/ N 玩家/ T tick，输出 tick p99、广播包数/字节、索引更新次数。
  6. `chunk-generate`（`qexed_world_plugin` 真实地形）：可选、耗时较长，放 `#[ignore]` 或单独参数启用，验证多 lane 与批量邻域复用。
- **回归门禁**：所有新基准加 `--strict` 阈值（先以基线 2–3 倍余量设宽松 smoke 线，防退化）；另外用计数型断言（生成次数/编码次数/写次数）做 CI 功能门禁，比 wall-clock 更稳定。
- **对比数据记录**：实现每个 P0 前后，在任务记录/报告中写入命令、机器信息、关键 p99 与计数变化，避免只凭感觉宣称优化。

---

## 8. 合规与实施建议

1. **合规红线**：
   - `gtasa-windows-matching` 为 GPL-3.0；不要把其源码、翻译片段、注释、结构体逐字段搬运、变量/函数改名式抄写放进 qexed（MIT）。
   - 实现 Agent 处理本报告时不需要再打开 GPL 源码；如确需查阅行为，只读取行为规格（如本报告），再用自己的数据结构/算法设计实现；在提交说明中记录「受其启发，独立重新设计」及来源路径/机制名即可。
   - 克隆目录 `E:\code\gtasa-windows-matching` 保留在 qexed 仓库外，不纳入 qexed git；不要在 qexed 中引用其源码片段。
2. **建议实施顺序**：
   - 先加最小观测/计数与基准骨架（可并入 P0-1 前置），记录基线；
   - **P0-1 持久化批处理 + RegionCache** 与 **P0-3 编码/存储紧凑化** 可并行（不同模块，但 `world.rs`/`nbt_chunk.rs` 有交叉，需串行合并）；
   - **P0-2 流式调度** 在 P0-3 的 `ChunkData`/编码接口稳定后收口（或先基于旧接口做队列/优先级/取消，随后接紧凑表示）；
   - **P0-4 外部桥接** 相对独立，可与其他并行（目标 `external_bridge.rs`/新模块 + `world.rs` 调用点），需与插件 owner 确认合并语义；
   - P1-1 并发地形（依赖 P0-2 队列接口）、P1-2 生命周期（依赖 P0-1/2/3）、P1-4 出站队列（独立小改动）、P1-3 实体（与实体功能排期绑定）；
   - P2 按观测结果取舍。
3. **正确性优先事项**：
   - `PlayWorld::chunk_in` 仅走 `generate_chunk`（无装饰）需确认；
   - `update_center_for` 缓存超限时可能删掉 dirty 区块（`world.rs:841-857` 未检查 dirty）应优先修复为「脏块钉住/先落盘」；
   - `write_chunk` 失败被吞（`let _ =`）需告警与重试。

---

## 9. 参考文件地图

### 9.1 GTASA 关键源码文件（相对 `E:\code\gtasa-windows-matching`）

| 主题 | 文件与关键符号 |
|---|---|
| 流式资源模型/状态/标志 | `src/Game/Renderer/Streaming.h`（`CStreamingInfo`、`CStreaming::Status/StreamChannel`、`STREAMING_*`、全局静态） |
| 流式请求/通道/内存/卸载 | `src/Game/Renderer/streaming.cpp`（`Update`、`PurgeRequestList`、`IsVeryBusy`、`AddModelsToRequestList`、`RequestModel`、`RemoveModel`、`ConvertBufferToObject`、`ProcessLoadingChannel`、`GetNextFileOnCd`、`RequestModelStream`、`LoadRequestedModels`、`LoadAllRequestedModels`、`LoadScene`、`MakeSpaceFor`、`DeleteLeastUsedEntityRwObject`、`DeleteRwObjectsBehindCamera`、`RemoveLeastUsedModel`、`RenderEntity`/`RemoveEntity`） |
| 世界与扇区 | `src/Game/Core/World.h/.cpp`（`ms_aSectors`/`ms_aRepeatSectors`/LOD 列表、`SECTOR_FROM_COORD`、scan code、`Process`、`ProcessLineOfSight`、`GetIsLineOfSightClear`、`FindObjectsInRange`、`Add/Remove`）；`src/Game/Core/Sector.h` |
| 实体/物理/引用 | `src/Game/Core/Entity.h/.cpp`（`CEntity`、`CFlags`、`Add/Remove`、LOD 字段、`LivesInThisNonOverlapSector`）；`Physical.h/.cpp`（`RemoveAndAdd`、moving list）；`references.cpp`（`RegisterReference/CleanUpOldReference/PruneAllReferencesInWorld`）；`Placeable.h`；`dma.h` |
| 对象池/链表/节点 | `src/Game/Core/Pools.h/.cpp`；`Templates/Pool.h`；`Templates/LinkList.h`；`Templates/Store.h`；`Core/PtrList.h/.cpp`；`Core/EntryInfoNode.h`；`Core/EntryInfoList.cpp` |
| 四叉树与区域资源 | `src/Game/Core/QuadTree.h/.cpp`；`Buildings/IplStore.h/.cpp`；`Collision/ColStore.h/.cpp`；`Collision/ColAccel.h/.cpp` |
| 渲染/LOD/可见性/遮挡（仅概念） | `src/Game/Core/Renderer.h/.cpp`（`ConstructRenderList`、`ScanWorld`、`AddEntityToRenderList`、`SetupMapEntityVisibility`、`SetupEntityVisibility`、`ScanSectorList`、`ScanBigBuildingList`、`RequestObjectsInFrustum`）；`Renderer/worldscan.h/.cpp`；`Renderer/occlusion.h/.cpp`；`Renderer/zonecull.h`；`RwStuff/VisibilityPlugins.h/.cpp` |
| 主循环/计时/负载监控 | `src/Game/Core/Main.cpp`（`Idle`）；`Core/Game.cpp`（`Process`、`TidyUpMemory` 等）；`Core/Timer.h/.cpp`；`Core/LoadMonitor.h/.cpp` |
| 事件/任务优先级 | `src/Game/Event/EventGroup.h/.cpp`；`src/Game/Task/TaskManager.h/.cpp` |
| 预热缓存/存档块 | `src/Game/ModelInfo/ModelInfoAccel.h/.cpp`；`SaveLoad/GenericGameStorage.h/.cpp`、`GenericGameStorage_overlap.cpp`、`savegame_overlay.cpp` |
| 网络（无参考实现） | `src/Game/Network/network.cpp`（注释说明原代码丢失）、`NetMessages.*`、`NetworkPC.*` |

### 9.2 qexed r1 关键文件（相对 `E:\code\qexed_r1`，行号随并发修改可能变化）

| 主题 | 文件与关键位置 |
|---|---|
| PlayWorld 状态/worker/缓存/持久化/流式/tick/广播/桥接 | `crates/status/qexed_play_world/src/world.rs`：`WorkQueue`(57-69)、`PlayWorld` 字段(86-101)、`background_worker`(190-221)、`build_chunk_frame`(224-248)、`chunk_in`(316-357)、`persist_chunk_in`(359-391)、`enqueue_for`(394-403)、`set_block_in`(429-457)、`surrounding`(499-511)、`cached_chunk_frames`(514-535)、`poll_ready_for`(755-806)、`update_center_for`(814-885)、`on_tick_for`(932-1010)、`on_exit`(1013-1047)、`broadcast_except_in`(1055-1083)、`handle_move_player_for`(1158-1238)、`external_player`/`apply_external_actions`(1768-1877) |
| 区块数据/NBT | `crates/status/qexed_play_world/src/nbt_chunk.rs`：`ChunkData`(12-23)、`from_nbt`(26-170)、`block`/`set_block`/`recompute_heightmaps`(172-223)、`level_chunk_with_light_payload`(225-238)、`to_nbt`(241-389) |
| 779 编码 | `crates/status/qexed_play_world/src/codec.rs`：`level_chunk_with_light_payload`(687-783)、`static_light_data`(652)、实体/菜单载荷(792-1005)、常量与帧构造 |
| 注册表 | `crates/status/qexed_play_world/src/registry.rs`：`Registry`(25-36)、加载(45+)、`block_state_id/name`/`is_fluid`(156-171) |
| 玩家会话/数据 | `crates/status/qexed_play_world/src/player.rs`：`PlayerSession`(562-582)、NBT 读写(760-965) |
| 维度/目录 | `crates/status/qexed_play_world/src/dimension.rs`：`normalize`、`region_dir` |
| 外部桥接 | `crates/status/qexed_play_world/src/external_bridge.rs`（`install/uninstall/has_sink/dispatch/dispatch_batch`） |
| Hooks/连接 tick | `crates/status/qexed_play_world/src/hooks.rs`（`tick_interval` 40ms、`on_tick`、`pending_work`）；`crates/status/qexed_play/src/lib.rs`（`play_loop`、`send_play_frames`、`PlayHooks`）；`crates/status/qexed_play/src/hooks.rs` |
| 世界生成插件 | `crates/plugin/qexed_world_plugin/src/lib.rs`：`WorldConfig`、`VanillaState`、`with_world`(223-259)、`ChunkSource` impl(283-341)；`crates/plugin/qexed_world_plugin/tests/vanilla_world.rs` |
| 地形生成与区域文件 | `crates/world/qexed_world/src/lib.rs`（`World::generate_chunk`、`generate_chunks`）；`src/region.rs`（`read_chunk`/`write_chunk`/`region_path`）；`src/chunk/nbt.rs`；`src/decoration/pipeline.rs` |
| 内核契约/调度/预算 | `crates/kernel/qexed_kernel/src/engine.rs`（`ChunkSource` 161-200、`WorldSource` 194-230 在 `world.rs`）；`world.rs`（`WorldDescriptor`、`WorldSource`）；`schedule.rs`（`Phase`/`Scheduler`/`CommandQueue`）；`budget.rs`（`PluginBudget` 4-81）；`plugin.rs`（`run_live_tick` 179-188）；`events.rs`/`event.rs`（冷/热事件、`HotEventTable`） |
| 服务器入口/RCON/tick | `crates/plugin/qexed_server/src/main.rs`（插件加载、全局 tick task、RCON）；`src/rcon_commands.rs`；`src/server_config.rs` |
| 进程插件传输 | `crates/plugin/qexed_plugin/src/process.rs`（协议帧、`ProcessHandle::request` 456-507、单连接串行 42/538-544、超时/推送）；`crates/plugin/qexed_plugin_api/src/bridge.rs`（`EventBatch/ActionBatch` 190-220）；`crates/plugin/qexed_sdk_core/src/remote.rs`、`sdk.rs`（`call_remote` 539+） |
| 基准 | `crates/plugin/qexed_bench_plugins/src/main.rs`（`ScenarioResult` 102-176、场景 `bench_zombies/bench_redstone/bench_hot_events/bench_registry/bench_tick`、`--strict`）；`tests/bench_plugins.rs` |
| 测试护栏 | `crates/status/qexed_play_world/tests/chunk_streaming.rs`（`FastChunkSource`、流式/卸载/编辑保留断言）；`tests/play_world.rs`；`tests/m22_gameplay.rs`；`tests/multiworld.rs`；`src/codec.rs` 内置编码探针测试；`crates/world/qexed_world/src/region.rs` 内置 roundtrip 测试 |

---

## 10. 最值得做的优化建议摘要（按优先级）

1. **P0 持久化去同步化**：`set_block_in` 只标脏入队；独立持久化线程批量编码并写 `.mca`；`RegionCache` 缓存文件句柄/头表，只写 4KB 扇区而非整文件；`dirty` 不静默丢、写失败重试可观测。目标：`world.rs`、`qexed_world/src/region.rs`、`nbt_chunk.rs`。
2. **P0 区块流式调度重做**：全局 `ChunkKey` ticket 表去重 + 优先级 + 过期取消 + 多玩家共享；`sent` 改固定视距环形数组/bitset 做差分；`poll_ready_for` 按每 tick 区块/字节预算下发，去掉全量 `ready` 扫描与每 tick 重建 HashSet；编码移出全局锁并缓存 `encoded`。目标：`world.rs`、`player.rs`。
3. **P0 编码与存储紧凑化**：`ChunkData` 改按 section 调色板/稀疏表示（内存从 ~0.79MB/块向 ≤0.2MB/块量级压缩，512 块约 400MB→<100MB 量级），编码调色板查重 O(n) 化并复用 scratch；高度图仅重算改动列；`level_chunk_with_light_payload` 输出逐字节不变。目标：`nbt_chunk.rs`、`codec.rs`。
4. **P0 外部事件桥接异步批处理**：热路径只入有界 outbox；专用 worker 每 tick 合并批量 `call_remote`（单在途、超时熔断、背压丢弃计数），动作经 inbox 下 tick 应用；消除每玩家每 tick / 每移动包的同步 IPC。目标：`world.rs`、`external_bridge.rs`、新 outbox 模块、`qexed_plugin/src/process.rs`。
5. **P1 并发地形生成与批量邻域复用**：`VanillaChunkSource` 按维度/线程 lane 池化生成器，去掉全局 `Mutex` 串行；接入多 worker；`generate_chunks` 消掉邻域 `Chunk` 反复搬移与重复计算；确认并修复流式路径只走 `generate_chunk`（无装饰）的语义差异。目标：`qexed_world_plugin/src/lib.rs`、`qexed_world/src/lib.rs`。
6. **P1 区块缓存字节预算与生命周期**：按字节上限 + 观察者引用计数 + dirty 钉住 + 近似 LRU 淘汰；修复 `update_center` 超限可能删除 dirty 区块的正确性隐患；淘汰放到安全点分摊执行。目标：`world.rs`、`nbt_chunk.rs`。
7. **P1 每玩家有界出站队列**：共享 payload 引用替代 `frames.to_vec()` 深拷贝；同 tick 同坐标 `block_update` 合并；按视距/关注范围过滤广播；队列上限 + 慢客户端背压；发送预算与区块下发共用。目标：`world.rs`、`qexed_play/src/lib.rs`。
8. **P1 实体空间索引与同步（前瞻）**：槽位池 + 代际 `EntityId`；16×16 cell 空间索引（仅跨 cell 重挂）；每玩家 tracked 集合差量 add/remove；每 tick 合并移动广播（每实体每玩家至多一条、最终状态）；远距离降频/冻结，独立于区块视距并支持上限截断。目标：新 `entity` 模块、`world.rs`、`codec.rs`。
9. **P2 自适应负载监控与观测基准**：借鉴 GTA `CLoadMonitor` 做 tick 阶段/流式/持久化/桥接指标与采样分级，驱动可配置降载；在 `qexed_bench` 新增 `chunk-encode`/`chunk-stream`/`block-edit-persist`/`external-bridge` 基准与 `--strict` 门禁；先测基线再优化。目标：`qexed_kernel`/`qexed_play_world`/`qexed_bench_plugins`/`qexed_server`。
10. **P2 对象池与缓存友好细节**：槽位池/代际句柄、线程局部编码 scratch、打包 `u64` 区块键 + 快速哈希、热字段连续布局、按 tick 分桶处理非关键维护任务。目标：按需落到实体/区块/编码模块。

> 报告结束。再次提醒：GTASA 为 GPL-3.0，只可借鉴机制与设计思想；任何实现请独立重新设计并保留行为测试与基准证据。
