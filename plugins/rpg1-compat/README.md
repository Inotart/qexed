# qexed.rpg1.compat

rpg1 首批 5 个自研插件（`entity_level`、`entity_model`、`hudinfo`、`level_stats`、`nameplate`）的 **qexed 原生进程插件等价实现**。

独立 workspace、MIT 许可；仅依赖 `qexed_plugin_api`、`qexed_plugin`（进程帧 helper）、`flate2`、`log`、`serde`/`serde_json`，不引入 JVM / Bukkit / MongoDB / WASM / SQL 依赖；所有状态存于插件进程内存，崩溃或重启不污染宿主存档。

## 构建

```powershell
cd plugins/rpg1-compat
$env:RUSTFLAGS = '-D warnings'
cargo build --release --all-targets
cargo test --all-targets
cargo clippy --all-targets -- -D clippy::disallowed_macros -D warnings
```

产物：`target/release/qexed_rpg1_compat.exe`（Linux 下为 `qexed_rpg1_compat`）。

## 安装与接入

将以下内容放到服务端的 `<QEXED_ROOT>/plugins/qexed.rpg1.compat/`：

```text
qexed.rpg1.compat/
├── plugin.toml              # id = "qexed.rpg1.compat", runtime = "process"
├── bin/
│   └── qexed_rpg1_compat.exe
└── config/                  # 可直接复制本仓库 config/ 目录
    ├── compat.yml
    ├── entity_level/config.yml
    ├── entity_model/config.yml
    ├── hudinfo/config.yml
    ├── level_stats/config.yml
    └── nameplate/config.yml
```

进程插件通过 `qexed_plugin::process` 协议 v1 帧通信，只声明 `dispatch` 方法；`OP_PING` / `OP_DESCRIBE` / `OP_CALL` / `OP_NOTIFY("reload")` / `OP_SHUTDOWN` 均兼容宿主 `ProcessRemotePlugin`。日志写 stderr，stdin/stdout 仅承载二进制帧。

宿主 `qexed_play_world::external_bridge` 通过 `QEXED_PLAY_EVENT_SERVICE` 选择服务名（默认 `qexed.play.events`，供 `plugins/v4-compat` 使用）：

```powershell
$env:QEXED_PLAY_EVENT_SERVICE = 'qexed.play.events.rpg1'
```

> **与 v4-compat 互斥**：`external_bridge` 是全局单服务槽，同一时刻只能接入一个外部事件插件；本清单使用独立服务名 `qexed.play.events.rpg1`，不会与 `qexed.play.events` 冲突，切换时只需改上述环境变量。

配置优先级：`<QEXED_ROOT>/plugins/rpg1-compat/config/`（也兼容 `<QEXED_ROOT>/plugins/qexed.rpg1.compat/config/` 吗？**不**——固定读取 `plugins/rpg1-compat/config/`）→ 内嵌默认配置（与 rpg1 `config.yml` 对齐）；缺失或语法错误时逐项回退默认值。支持 `<module>/config.yml` 与 `<module>.yml` 两种布局；`compat.yml` 控制权限白名单与 pyrpc 压缩方式。

## 命令与宿主动作

| 模块 | 命令（别名） | 权限 |
|---|---|---|
| `entity_level` | `/entitylevel get\|set <等级>\|add <数量>\|reload`（`elevel`, `lv`；后接可选目标 id） | `entitylevel.admin`（`compat.yml` 白名单，默认 `*`） |
| `entity_model` | `/entitymodel set <qexed:xxx>\|clear\|info\|adopt\|reload`（`emodel`, `em`） | `entitymodel.admin`（同上） |
| `hudinfo` | `/hudinfo reset\|pos <on\|off>\|gameplay <文本\|off>\|reload`（`hi`） | 无 |
| `level_stats` | `/levelstats reload\|info`（`lstats`） | `levelstats.admin`（同上） |
| `nameplate` | `/np nameonly\|combat\|name <文案>\|cast <技能> <秒> [1/0]\|stop\|remove\|hp`（`nameplate`） | 无（与 Java 一致） |

使用的宿主动作全部来自 `qexed_plugin_api::bridge::ExternalAction`：`SetEntityMeta` / `SetPlayerMeta`（namespace `qexed:entity_level`、`qexed:entity_model`、`level_stats`、`qexed:nameplate`）、`EntityUpsert`、`SetEntityAttributes` / `SetPlayerAttributes` / `SetHealth`、`EntityAttackResult`、`SendPluginMessage`（`qexed:entity_meta`、`floodgate:netease`、`qexed_hudinfo`、`qexed_nameplate`）、`BossBar` / `RemoveBossBar`、`SystemMessage`。

## 与 Java 原版的差异与未覆盖项

1. **事件模型缺口**：宿主 `ExternalEvent` 无 `EntitySpawn` / `EntityDeath` / `EntityLevelChange` / `FoodLevelChange` / `PlayerItemConsume` / `EntityShootBow` / `PlayerRespawn` / `PlayerTeleport` / `PlayerChangedDimension` / `ServerTick`。因此：
   - `PlayerJoin` / `BlockBreak` / `NpcInteract` / `PlayerAttack` 承担实体 spawn 与等级 meta 自愈推送；`PlayerDeath` / `PlayerLeave` 清内存等级与模型状态；
   - 命令目标无法查询「附近最近 LivingEntity」，退化为「最近一次攻击/交互实体 → 命令玩家自身」，并支持显式目标 id；
   - 等级变化通过同批次 `pending_level_changes` 在同一进程内直接驱动 `level_stats` 与 `nameplate`，不依赖 `EntityLevelChangeEvent`；
   - 饥饿池与 Boss 元数据通过入站 `PluginMessage` 通道 `qexed:level_stats_food` / `qexed:nameplate_meta` 驱动；食物值覆写、击杀经验倍率缩放（`scaled_exp` 纯函数已实现）、掉落表（`roll_loot` 已实现）需宿主补 `FoodLevelResult` / `EntityDeathResult` 才能落地。
2. **命令权限**：`ExternalEvent::Command` 不携带 op/权限位，采用 `compat.yml` 白名单近似（默认 `*` 放行）；严格权限需宿主在命令入口先行判定。
3. **pyrpc 客户端协议**：Java `pyrpc` 出站恒为 `gzip(MessagePack(["ModEventS2C", ["qexed","uiClient", event, payload], nil]))`，走 `floodgate:netease`；本插件默认 **zlib**（`compat.yml` 可切 `gzip` 对齐），payload 为与 Java Map 字段同名的 JSON 等价对象（不含 NetEase ModSDK 私有类型/二进制扩展），并可选同时下发 `qexed_hudinfo` / `qexed_nameplate` 纯 JSON 通道。无 NetEase 客户端 UI 渲染验证，仅做协议帧注入验证。
4. **nameplate 自动改名**：采用规格 §B.4 方案 A，真正生效 `auto-name.format-entity` 与 `digit-style`（Java 源码里这两项为死配置，显示由 Geyser 组装 `[lv.x]`），并发 4 段 `qexed:entity_meta` 作为 Geyser 兼容补充；`set`/`remove` 原版按 48 格同世界广播、`cast` 发 `getTrackedBy()`，本实现退化为按当前事件玩家单发；原生 BossBar 实体（凋灵/末影龙/监守者）的 `restore` 分支未覆盖。
5. **level_stats**：`player.enabled=false`（rpg1 实际配置）时跳过玩家 `MAX_HEALTH` / `ATTACK_DAMAGE` 写入（由 Limiter 单写），仅同步饥饿池 KV、怪物属性与弓箭伤害补偿（`EntityAttackResult`）；`fix-stuck-arrow` / `bow.speed-base` 因宿主无弹射物系统未实现；`mob.attribute-max-health-cap` 反射解除 NMS 上限不适用；`origHp/origAtk` 使用插件内置常见实体默认属性表（宿主 registry 暂无默认属性表）。
6. **entity_model**：玩家自定义名不通过实体数据包下发，对玩家仅写 `SetPlayerMeta`；`default-visible` 与原版一样不参与可见性计算；reload 时重建覆盖表（修正原版只增不清的残留）。
7. **周期任务**：基于 `PlayerTick.tick` 计数实现延迟与周期推送（Join 20t/60t、hudinfo 5s 自愈、level_stats 1s 刷新、nameplate 10t BossBar / 自动改名），无法精确还原 Java 毫秒级异步施法计时（误差 ≤50ms）。

## 测试

- 单元测试 26 项（含 5 个模块的公式/编码/命令解析/状态机、YAML 子集解析、MessagePack+zlib/gzip 编解码、进程帧 helper）
- 二进制单元测试 2 项（Describe/Call/Notify 帧布局）
- 集成测试 6 项（真实 `EventBatch` JSON 帧驱动 `dispatch` 并断言 `ActionBatch` 动作与进程帧往返）

```text
test result: ok. 26 passed; 0 failed
test result: ok. 2 passed; 0 failed
test result: ok. 6 passed; 0 failed
```
