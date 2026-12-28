# 编译并打包自写 Java 测试插件集（仅 javac + jar，无 Maven/Gradle）。
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$bridgeClasses = Join-Path $root '..\plugins\bukkit-bridge\build\classes'
if (-not (Test-Path (Join-Path $bridgeClasses 'qexed\bridge\Main.class'))) {
    throw "bridge classes missing at $bridgeClasses; run plugins/bukkit-bridge/build.ps1 first"
}

$javac = $null
$jarTool = $null
if ($env:JAVA_HOME -and (Test-Path (Join-Path $env:JAVA_HOME 'bin\javac.exe'))) {
    $javac = Join-Path $env:JAVA_HOME 'bin\javac.exe'
    $jarTool = Join-Path $env:JAVA_HOME 'bin\jar.exe'
} elseif (Test-Path 'C:\Users\12198\.jdks\openjdk-25.0.2\bin\javac.exe') {
    $javac = 'C:\Users\12198\.jdks\openjdk-25.0.2\bin\javac.exe'
    $jarTool = 'C:\Users\12198\.jdks\openjdk-25.0.2\bin\jar.exe'
} else {
    $javac = (Get-Command javac -ErrorAction Stop).Source
    $jarTool = (Get-Command jar -ErrorAction Stop).Source
}

$plugins = @(
    @{ Name = 'T3SmokePlugin'; Source = 'src\qexed\test\smoke\SmokePlugin.java' },
    @{ Name = 'T3EventPlugin'; Source = 'src\qexed\test\event\EventPlugin.java' },
    @{ Name = 'T3ChatFilterPlugin'; Source = 'src\qexed\test\chat\ChatFilterPlugin.java' }
)

foreach ($plugin in $plugins) {
    $stage = Join-Path $root "build\$($plugin.Name)"
    Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    Copy-Item (Join-Path $root "plugins\$($plugin.Name)\plugin.yml") (Join-Path $stage 'plugin.yml')
    & $javac -encoding UTF-8 -cp $bridgeClasses -d $stage (Join-Path $root $plugin.Source)
    if ($LASTEXITCODE -ne 0) { throw "javac failed for $($plugin.Name)" }
    $jarFile = Join-Path $root "plugins\$($plugin.Name).jar"
    & $jarTool --create --file $jarFile -C $stage .
    if ($LASTEXITCODE -ne 0) { throw "jar failed for $($plugin.Name)" }
    Write-Host "built $jarFile"
}
