# qexed_entity_packet

26.4.1（协议 **779**）**实体包专用 crate**：从官方映射字节码与 `entity_types.tsv` 数据化生成字段布局与元数据序列化器表，提供纯函数严格编解码，以及按 `entity_type_id` 路由的数据化生成 hook 接口。仅依赖 MIT crate（`qexed_packet` / `qexed_entity` / `bytes` / `serde` / `serde_json` / `thiserror`），无实体 AI 或物理实现。

## 覆盖范围

- **6 个实体相关包**（字段顺序、类型、编码口径全部由 `joined-26.4.1.jar` 的 `STREAM_CODEC` / `<init>(ByteBuf)` / `<clinit>` 提取）：
  | 包名 | Java 类 | 字段数 |
  |---|---|---|
  | `minecraft:add_entity` | `ClientboundAddEntityPacket` | 11 |
  | `minecraft:set_entity_data` | `ClientboundSetEntityDataPacket` | 2 |
  | `minecraft:remove_entities` | `ClientboundRemoveEntitiesPacket` | 1 |
  | `minecraft:teleport_entity` | `ClientboundTeleportEntityPacket` | 7 |
  | `minecraft:set_entity_motion` | `ClientboundSetEntityMotionPacket` | 2 |
  | `minecraft:interact` | `ServerboundInteractPacket` | 4 |
- **44 个 `EntityDataSerializers.bootstrap()` 序列化器 ID 与值编码规则**（`data/779/entity_data_serializers.json`）。注意：779 是**协议版本**，实体注册表为 **163** 个（`entity_types.tsv`）；官方注册顺序中 `ITEM_STACK=7`、`DIRECTION=12`、`OPTIONAL_GLOBAL_POS=33`、`PAINTING_VARIANT=34`、`DYE_COLOR=43`。
- **26.4.1 特有的 `LpVec3`（`Vec3.LP_STREAM_CODEC`）**：按 `net.minecraft.network.LpVec3` 量化实现，1 / 6 / 6+VarInt 字节，保留 `scale` + 15-bit packed 分量保证字节级往返一致。
- **严格解码**：拒绝截断、尾随字节、非法 UTF-8、越界实体类型/序列化器/手/Relative 位集 ID、非法量化参数；40/44 序列化器完整值解码，其余 4 个注册表依赖型（`ITEM_STACK=7`、`PARTICLE=16`、`PARTICLES=17`、`RESOLVABLE_PROFILE=41`）支持 `MetadataValue::Raw` 原样编码，严格解码返回 `UnsupportedSerializerValue`。

## 数据化生成

```bash
python crates/entity/qexed_entity_packet/tools/gen_entity_packets.py            # 统计预览
python crates/entity/qexed_entity_packet/tools/gen_entity_packets.py --apply   # 写入生成物
python crates/entity/qexed_entity_packet/tools/gen_entity_packets.py --check   # 校验无漂移
```

只读输入：
- `crates/protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar`
- `crates/status/qexed_play_world/data/779/entity_types.tsv`

产出 5 个生成物（LF、幂等）：
- `data/779/entity_packets.json`
- `data/779/entity_data_serializers.json`
- `src/generated/779/packets.rs`、`serializers.rs`、`entity_types.rs`

生成器内置 `tools/classfile.py` 最小 classfile 解析器，直接读取常量池、`Code` 与 `BootstrapMethods`，不依赖 `javap` 或网络；jar 字节码布局变化时 `--check` 会报漂移并返回 1。

## 纯函数 API

```rust
use qexed_entity_packet::{
    AddEntityPacket, encode_add_entity, decode_add_entity,
    LpVec3, MetadataEntry, MetadataValue,
};

let pkt = AddEntityPacket {
    entity_id: 42,
    uuid: [0x11; 16],
    entity_type_id: 32, // minecraft:creeper
    x: 1.5, y: 64.0, z: -12.25,
    movement: LpVec3::from_doubles(1.0, 2.5, -3.0),
    x_rot: 10, y_rot: 128, y_head_rot: 200, data: 0,
};
let bytes = encode_add_entity(&pkt)?;
let decoded = decode_add_entity(&bytes)?; // 严格校验 163 个内置 ID
```

`encode_*` / `decode_*` 对 6 个包成对提供；`decode_add_entity_with_hooks` 额外接受 hook 注册的自定义实体类型 ID。所有编解码委托 `qexed_packet::{PacketReader, PacketWriter, net_types::{VarInt, VarLong}}`，与 `qexed_entity` 的 `EntityKind` / `EntityDataSerializerKind` 事实库对齐。

## 数据化 hook 用法

`EntityPacketHook` 允许宿主以 JSON 声明自定义实体类型 ID、元数据槽位、序列化器与初始字段，无需改包编码核心；按 `entity_type_id` 路由，第三方注册优先于 `data/779/*` 内置定义，注销后自动恢复内置路由。

```rust
use std::sync::Arc;
use qexed_entity_packet::{EntityPacketHook, EntityPacketHookRegistry};

struct MyHook { json: String }
impl EntityPacketHook for MyHook {
    fn name(&self) -> &'static str { "qexed:redstone_probe_hook" }
    fn definitions_json(&self) -> &str { &self.json }
}

let registry = EntityPacketHookRegistry::new();
let hook: Arc<dyn EntityPacketHook> = Arc::new(MyHook {
    json: r#"{
        "entity_type_id": 9001,
        "key": "qexed:redstone_probe_orb",
        "add_data": 7,
        "metadata_slots": [
            { "slot": 8, "serializer": 8, "name": "powered" },
            { "slot": 9, "serializer": 1, "name": "signal_strength" }
        ],
        "initial_values": [
            { "slot": 8, "serializer": 8, "value": false },
            { "slot": 9, "serializer": 1, "value": 15 }
        ]
    }"#.into(),
});
registry.register(hook)?;
let initial_bytes = registry.encode_initial_metadata(9001)?; // 含 0xFF 终止符
registry.unregister("qexed:redstone_probe_hook")?;
```

> **红石说明**：红石粉、红石中继器、比较器等在 Minecraft 中属于**方块**（block / block entity），不是实体。上面的 `qexed:redstone_probe_orb` 仅为假想自定义实体，用来演示 hook 的数据化扩展能力，并非把红石当作实体。

`definitions_json()` 支持单个对象、数组或 `{ "definitions": [...] }`；`serializer` 必须在 `0..=43` 且与 `EntityDataSerializers` 值编码一致，`slot` 在 `0..=254` 且不可重复。

## 接线点（待主会话验证）

主会话后续可将 `crates/status/qexed_play_world` 中重复的手写实现收敛到本 crate：

- `src/codec.rs` 的 `add_entity_payload` → `encode_add_entity`
- `src/codec.rs` 的 `set_entity_data_payload` / `entity_health_payload` / `entity_custom_name_payload` / `entity_item_payload` → `encode_set_entity_data` + `MetadataEntry`
- `src/codec.rs` 的 `remove_entities_payload` / `teleport_entity_payload` → `encode_remove_entities` / `encode_teleport_entity`
- `src/world/paintings.rs`、`src/orbs.rs`、`src/explosions.rs`、`src/spawning.rs`、`src/world/pick.rs`、`src/world/combat.rs` 中的对应手写解析/构造 → `decode_*` / `encode_*`

本 crate 未改动任何现有文件；接线与端到端联调由主会话负责验证。

## 限制

- 不实现实体 AI、物理、刻度推进或行为目标（这些属于 `qexed_entity` / 世界模拟层）。
- 4 个注册表依赖型序列化器值仅支持 `Raw` 原样字节透传编码；严格解码会显式拒绝而非猜测字节边界。
- `SetEntityData` 包本身不带 `entity_type_id`，因此 hook 的 `on_set_entity_data` 为广播回调；按实体类型路由由宿主结合 `EntityPacketHookRegistry::resolve` / `notify_add_entity` 完成。

## 验证

```bash
cargo test -p qexed_entity_packet --offline
cargo clippy -p qexed_entity_packet --all-targets --offline -- -D warnings
python crates/entity/qexed_entity_packet/tools/gen_entity_packets.py --check
```
