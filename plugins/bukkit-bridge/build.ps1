# 编译独立 Java 桥（仅 javac，无 Maven/Gradle 外部依赖）。
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$src = Join-Path $root 'src\java'
$out = Join-Path $root 'build\classes'

$javac = $null
if ($env:JAVA_HOME -and (Test-Path (Join-Path $env:JAVA_HOME 'bin\javac.exe'))) {
    $javac = Join-Path $env:JAVA_HOME 'bin\javac.exe'
} elseif (Test-Path 'C:\Users\12198\.jdks\openjdk-25.0.2\bin\javac.exe') {
    $javac = 'C:\Users\12198\.jdks\openjdk-25.0.2\bin\javac.exe'
} else {
    $javac = (Get-Command javac -ErrorAction Stop).Source
}

New-Item -ItemType Directory -Force -Path $out | Out-Null
$files = @(Get-ChildItem -Recurse -Filter '*.java' -Path $src | ForEach-Object { $_.FullName })
if ($files.Count -eq 0) { throw "no Java sources under $src" }
& $javac -encoding UTF-8 -d $out @files
if ($LASTEXITCODE -ne 0) { throw "javac failed with exit code $LASTEXITCODE" }
Write-Host "compiled $($files.Count) bridge sources -> $out"
