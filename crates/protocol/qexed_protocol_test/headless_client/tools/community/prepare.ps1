# 1.7.2–1.14.3 社区 Yarn 映射无头原版客户端运行库准备脚本。
#
# 用法：
#   .\prepare.ps1 -Version 1.9.1
#   .\prepare.ps1 -All
#
# 流程：下载 Mojang 官方混淆 client jar 与运行库依赖 → 下载 Legacy Fabric Yarn /
# Fabric Yarn 映射 → 生成扁平化社区映射（build_flat_tiny.py）→ TinyRemapper
# 输出 build\community-libs\<V>\flat-named-<V>.jar 与 flat-index-<V>.properties。
# 所有中间产物缓存于 $env:QEXED_COMMUNITY_WORK（默认 %TEMP%\opencode\community）。
param(
    [string]$Version,
    [switch]$All
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$headless = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$work = if ($env:QEXED_COMMUNITY_WORK) { $env:QEXED_COMMUNITY_WORK } else { Join-Path $env:TEMP 'opencode\community' }
$outRoot = Join-Path $headless 'build\community-libs'
$jdk = 'C:\Users\12198\.jdks\openjdk-25.0.2\bin'
$cache = Join-Path $env:USERPROFILE '.gradle\caches\modules-2\files-2.1'
New-Item -ItemType Directory -Force -Path $work, $outRoot | Out-Null

$mapVersions = @{
    '1.7.2'  = 'legacy|1.7.2+build.604'
    '1.7.10' = 'legacy|1.7.10+build.603'
    '1.8'    = 'legacy|1.8+build.604'
    '1.9'    = 'legacy|1.9.4+build.604'
    '1.9.1'  = 'legacy|1.9.4+build.604'
    '1.9.2'  = 'legacy|1.9.4+build.604'
    '1.9.3'  = 'legacy|1.9.4+build.604'
    '1.10'   = 'legacy|1.10.2+build.604'
    '1.11'   = 'legacy|1.11.2+build.604'
    '1.11.1' = 'legacy|1.11.2+build.604'
    '1.12'   = 'legacy|1.12.2+build.604'
    '1.12.1' = 'legacy|1.12.2+build.604'
    '1.12.2' = 'legacy|1.12.2+build.604'
    '1.13'   = 'legacy|1.13.2+build.604'
    '1.13.1' = 'legacy|1.13.2+build.604'
    '1.13.2' = 'legacy|1.13.2+build.604'
    '1.14'   = 'fabric|1.14+build.21'
    '1.14.1' = 'fabric|1.14.1+build.10'
    '1.14.2' = 'fabric|1.14.2+build.7'
    '1.14.3' = 'fabric|1.14.3+build.13'
}

$versions = if ($All) { @($mapVersions.Keys) } else { @($Version) }
if (-not $versions -or ($versions.Count -eq 1 -and -not $mapVersions.ContainsKey($versions[0]))) {
    throw "Usage: .\prepare.ps1 -Version <one of: $($mapVersions.Keys -join ', ')> | -All"
}

$manifest = Invoke-RestMethod 'https://piston-meta.mojang.com/mc/game/version_manifest_v2.json' -TimeoutSec 60
$dl = {
    param([string]$Url, [string]$Dest)
    if (-not (Test-Path $Dest) -or (Get-Item $Dest).Length -eq 0) {
        Invoke-WebRequest $Url -OutFile $Dest -TimeoutSec 180
    }
}

foreach ($v in $versions) {
    $rt = Join-Path $work "runtime-libs\$v"
    New-Item -ItemType Directory -Force -Path $rt | Out-Null
    $entry = $manifest.versions | Where-Object { $_.id -eq $v } | Select-Object -First 1
    if (-not $entry) { throw "Minecraft version not found in manifest: $v" }
    $ver = Invoke-RestMethod $entry.url -TimeoutSec 60
    & $dl $ver.downloads.client.url (Join-Path $rt "client-$v.jar")
    foreach ($lib in $ver.libraries) {
        $art = $lib.downloads.artifact
        if ($null -ne $art) {
            & $dl $art.url (Join-Path $rt $art.path.Replace('/', '_'))
        }
    }

    $spec = $mapVersions[$v].Split('|')
    $repo = $spec[0]
    $yarnVer = $spec[1]
    $maps = Join-Path $work 'mappings'
    New-Item -ItemType Directory -Force -Path $maps | Out-Null
    $tinyPath = Join-Path $maps "$yarnVer.tiny"
    if (-not (Test-Path $tinyPath) -or (Get-Item $tinyPath).Length -lt 1000) {
        $enc = [uri]::EscapeDataString($yarnVer)
        $url = if ($repo -eq 'legacy') {
            "https://repo.legacyfabric.net/repository/legacyfabric/net/legacyfabric/yarn/$enc/yarn-$enc.jar"
        } else {
            "https://maven.fabricmc.net/net/fabricmc/yarn/$enc/yarn-$enc.jar"
        }
        $jar = Join-Path $work "jars\yarn-$yarnVer.jar"
        New-Item -ItemType Directory -Force -Path (Split-Path $jar) | Out-Null
        & $dl $url $jar
        python -c "import sys,zipfile;z=zipfile.ZipFile(sys.argv[1]);n=[x for x in z.namelist() if x.endswith('mappings.tiny')][0];open(sys.argv[2],'wb').write(z.read(n))" $jar $tinyPath
    }

    if (-not (Test-Path (Join-Path $maps "mcp-$v.tiny"))) {
        # 1.13/1.13.1 的 MCP 精确类名映射来自 Forge mcp_config，若缓存缺失则提示。
        if ($v -eq '1.13' -or $v -eq '1.13.1') {
            throw "Missing $maps\mcp-$v.tiny (Forge mcp_config class mapping); see headless_client/tools/community/mapping_spec.md"
        }
    }

    python (Join-Path $PSScriptRoot 'build_flat_tiny.py') $v
    if ($LASTEXITCODE -ne 0) { throw "build_flat_tiny.py failed for $v" }

    $outDir = Join-Path $outRoot $v
    New-Item -ItemType Directory -Force -Path $outDir | Out-Null
    Get-ChildItem $rt -Filter '*.jar' | Where-Object { $_.Name -ne "client-$v.jar" } | Copy-Item -Destination $outDir -Force
    $trCp = @(
        (Get-ChildItem $cache -Recurse -Filter 'tiny-remapper-0.14.1.jar' | Select-Object -First 1 -ExpandProperty FullName)
        (Get-ChildItem $cache -Recurse -Filter 'mapping-io-0.8.0.jar' | Select-Object -First 1 -ExpandProperty FullName)
        (Get-ChildItem $cache -Recurse -Filter 'asm-9.9.jar' | Select-Object -First 1 -ExpandProperty FullName)
        (Get-ChildItem $cache -Recurse -Filter 'asm-commons-9.9.jar' | Select-Object -First 1 -ExpandProperty FullName)
        (Get-ChildItem $cache -Recurse -Filter 'asm-tree-9.9.jar' | Select-Object -First 1 -ExpandProperty FullName)
        (Get-ChildItem $cache -Recurse -Filter 'asm-util-9.9.jar' | Select-Object -First 1 -ExpandProperty FullName)
        (Get-ChildItem $cache -Recurse -Filter 'asm-analysis-9.9.jar' | Select-Object -First 1 -ExpandProperty FullName)
    ) -join ';'
    $deps = @(Get-ChildItem $outDir -Filter '*.jar' | Where-Object { $_.Name -notlike 'flat-named-*' -and $_.Name -notlike 'named-*' } | ForEach-Object FullName)
    $trArgs = @('-cp', $trCp, 'net.fabricmc.tinyremapper.Main', (Join-Path $rt "client-$v.jar"),
        (Join-Path $outDir "flat-named-$v.jar"), (Join-Path $work "flat-$v.tiny"),
        'official', 'named', '--ignoreConflicts') + $deps
    & "$jdk\java.exe" @trArgs 2>&1 | Out-File (Join-Path $work "tr-flat-$v.log") -Encoding utf8
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path (Join-Path $outDir "flat-named-$v.jar"))) {
        throw "TinyRemapper failed for $v; see $work\tr-flat-$v.log"
    }
    Write-Output "COMMUNITY_READY $v yarn=$yarnVer out=$outDir"
}
