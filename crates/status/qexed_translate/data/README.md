# qexed_translate 离线映射数据

本目录仅存放筛选后的**纯数据文件**（JSON），用于 `tools/gen_mappings.py` 离线生成
`src/mappings_generated.rs`。运行时不读取 JSON、不联网，全部为只读 `&'static` 静态表。

## 来源与许可证

- **ViaVersion/Mappings**：<https://github.com/ViaVersion/Mappings>
  - clone commit SHA：`b52766e764d6bc791a15c14905cdb06e17188542`
  - 本目录只复制 `mappings/` 下的 JSON 数据文件（`mappings/mapping-<v>.json` 与
    `mappings/diff/mapping-<from>to<to>.json`），未复制 `src/` 下任何 Java/Python
    生成器代码，也未复制 ViaVersion Java 代码。
  - 仓库 SPDX 为 GPL-3.0，但 README §License 原文明确：
    > "The Java and Python code is licensed under the GNU GPL v3 license. The files under `mappings/` are free to copy, use, and expand upon in whatever way you like."
    因此 `mappings/` 数据文件可自由复制、使用与扩展，不构成 GPLv3 传染。
- **Minecraft 官方 `--reports`**：本地 `tmp_mc_data/{26.1,26.2,26.3,26.4,26.4.1}/gen/reports/{registries,blocks}.json`
  （与 ViaVersion `MappingsGenerator` 同源；已筛选为仅保留带 `protocol_id` 的注册表与
  `blockstates`，并规范化为 ViaVersion 的短名 + 属性字符串风格）。

## 数据源分工

| 范围 | 权威来源 | 说明 |
|---|---|---|
| 1.8–26.1（协议 47..774） | `viaversion/mapping-*.json` | 数组下标即协议数值 ID；1.12 的稀疏旧版 `id<<4\|data` 表与标签表保留为 `EXTRA_REGISTRY_DATA` |
| 26.1–26.4（协议 775..778） | `official/*.json` + `viaversion/mapping-*.json` | 官方 96–98 注册表更全；与 ViaVersion 重叠的键保留 ViaVersion 的手动修正（如 26.1–26.3 的 `brigadier:*`） |
| 26.4.1（协议 779） | 别名到 778（26.4） | `26.4.json` 与 `26.4.1.json` 官方报告字节级一致（SHA256 相同）；生成器校验后才发射别名 |
| 补丁版本（108/109/316/338/340/401/480/485/490/498/575/578/736/753/754/756/758/760） | 别名到对应主版本 | 同一注册表快照，依据 ViaVersion ProtocolVersion 版本族；共 19 条别名（含 779→778） |
| 相邻/双向版本 diff | `viaversion/diff/*.json` | 61 份文件（其中 60 份落在正式协议号对上）；字符串值进 `DIFF_ENTRIES`，结构化值进 `DIFF_STRUCTURED`，`""` 表示不可映射 |
| 协议 4/5（1.7.2/1.7.4） | 无 | `mapping-1.7.10.json` 为 `{}`，无 1.7.2/1.7.4 数据；查询返回 `None`，不伪造 |

## 目录清单

- `viaversion/mapping-<v>.json` × 33：1.8, 1.9, 1.9.4, 1.10, 1.11, 1.12, 1.13, 1.13.2,
  1.14, 1.15, 1.16, 1.16.2, 1.17, 1.18, 1.19, 1.19.3, 1.19.4, 1.20, 1.20.2, 1.20.3,
  1.20.5, 1.21, 1.21.2, 1.21.4, 1.21.5, 1.21.6, 1.21.7, 1.21.9, 1.21.11, 26.1, 26.2,
  26.3, 26.4。
- `viaversion/diff/mapping-<from>to<to>.json` × 61：含双向 diff；愚人节/特殊版本 diff
  未复制。
- `official/{26.1,26.2,26.3,26.4,26.4.1}.json` × 5：筛选后的官方注册表快照。

## 覆盖范围

- 静态表：33 个协议（47..778）+ 19 条别名（含 779→778）= 52 个协议可查；
  108 个注册表名称；645 张表；766,637 条 ID 映射；6 份额外聚合数据 +
  2,404 条稀疏键映射（1.12 旧版数值表）。
- diff：60 对正式协议号（其中 59 对有有效条目，1.9.4→1.9 全为 `""`），
  7,425 条字符串 diff + 1,103 条结构化 diff（blockstate 规则 / tags / materials /
  custom_model_data）。

## 已知缺口

1. 协议 4/5（1.7.2/1.7.4）无注册表映射；1.8 及更早的 block/item/entity 数值 ID
   表不在 ViaVersion/Mappings 中。
2. 26.4 组件化物品的完整 NBT/结构化载荷与 `registry_data` 完整内容不在本数据源中，
   需另建数据源。
3. 本层只做静态表查询与覆盖层；53 跳业务改写逻辑、包结构、加密/密钥交换不在本层。
4. 相邻 diff 对 771→772（1.21.6→1.21.7）仅有反向 772→771。

## 重新生成

```bash
python crates/status/qexed_translate/tools/gen_mappings.py --check  # 校验无漂移
python crates/status/qexed_translate/tools/gen_mappings.py --apply  # 幂等重生成
```
