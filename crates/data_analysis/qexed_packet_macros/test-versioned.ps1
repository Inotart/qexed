# 一键测试入口：运行版本化宏与协议层的全部测试、覆盖校验与工作区检查。
# 用法：powershell -File test-versioned.ps1 --suite all
#
# 覆盖：包名显式绑定、字段级三维收窄、同名字段多声明、拆两个 struct 各自单方向、
# 恒不活跃字段告警、槽位零/多命中报错、组合覆盖冲突报错、布局等价类去重（含方向差异）、
# ID 按组合生成、全量覆盖校验（缺失能被抓到）、已有文件不被覆盖、JSON 查不到包名报错、
# 反序与混粒度诊断。
param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Arguments
)

$ErrorActionPreference = "Continue"
$repo = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))

function Invoke-Step {
    param([string]$Name, [scriptblock]$Action)
    Write-Host ""
    Write-Host "=== $Name ===" -ForegroundColor Cyan
    # cargo 把进度写到 stderr；不能让它触发 ErrorActionPreference 终止。
    $ErrorActionPreference = "Continue"
    & $Action
    $code = $LASTEXITCODE
    if ($code -ne 0) { throw "$Name failed (exit $code)" }
}

Push-Location $repo
try {
    # 宏 crate：集成测试（含新式 #[packet] 语法）+ compile_fail 文档测试。
    Invoke-Step "qexed_packet_macros --all-targets" { cargo test -p qexed_packet_macros --all-targets }
    Invoke-Step "qexed_packet_macros --doc (compile_fail)" { cargo test -p qexed_packet_macros --doc }

    # 协议层：粘合层、ID、独立全量覆盖校验、脚手架不覆盖已有文件。
    Invoke-Step "qexed_protocol (all targets)" { cargo test -p qexed_protocol --all-targets }
    # 协议层 compile_fail 文档测试：占位类型不得实现 Packet / PacketCodec。
    Invoke-Step "qexed_protocol --doc (compile_fail)" { cargo test -p qexed_protocol --doc }

    # 官方 26.4.1（协议 779）实测 oracle：264 条 ID 全量对照 + 协议/帧层 golden。
    Invoke-Step "qexed_protocol_test (官方 779 oracle)" { cargo test -p qexed_protocol_test }

    # 独立校验 bin：扫描 JSON 并集并逐项断言 Rust 侧类型存在。
    Invoke-Step "verify_packets (全量覆盖校验)" { cargo run -p qexed_protocol --bin verify_packets }

    # 脚手架 --check：只报告漂移，不写文件。
    Invoke-Step "packet_scaffold --check (漂移报告)" { cargo run -p qexed_protocol --bin packet_scaffold -- --check }

    # 说明：`cargo check --workspace` 当前会被 crates/network/qexed_network 阻断——
    # packet_write.rs 仍引用已从 qexed_packet::Packet 删除的 `T::ID`（E0599）。
    # 该 crate 不在本次改动范围（不修改 qexed_packet / qexed_network），
    # 因此这里仅检查本次涉及的包；完整 workspace 报错已记录在 notes。
    Invoke-Step "cargo check (packet / macros / protocol)" { cargo check -p qexed_packet -p qexed_packet_macros -p qexed_protocol }

    Write-Host ""
    Write-Host "ALL SUITES PASSED" -ForegroundColor Green
} finally {
    Pop-Location
}
