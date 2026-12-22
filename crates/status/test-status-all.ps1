# 一键测试入口：全版本进服链路（status / login / configuration / door）与相关底层 crate。
# 用法：powershell -File crates/status/test-status-all.ps1 --suite all
#
# 覆盖：协议 4..=779 全协议状态、离线/在线（MockVerifier）流程、26.4 X25519/HKDF 新流程、
# 旧版 RSA 流程、压缩开关、协议范围拒绝、边界协议、超时与 Door 生命周期。
param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Arguments
)

$ErrorActionPreference = "Continue"
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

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
    Invoke-Step "flow crates (auth/network/protocol/status/login/configuration/play/translate/door)" {
        cargo test -p qexed_auth -p qexed_network -p qexed_protocol -p qexed_status -p qexed_login -p qexed_configuration -p qexed_play -p qexed_translate -p qexed_door
    }
    Invoke-Step "cargo check --workspace" { cargo check --workspace }
    Invoke-Step "cargo test --workspace" { cargo test --workspace }

    Write-Host ""
    Write-Host "ALL SUITES PASSED" -ForegroundColor Green
} finally {
    Pop-Location
}
