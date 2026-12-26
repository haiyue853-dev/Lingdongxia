# 在安装了 Rust MSVC 和 Windows SDK 的 x64 开发命令行中运行。
param(
    [Parameter(Mandatory=$true)][string]$PackageDirectory,
    [Parameter(Mandatory=$true)][string]$OutputFile
)
$ErrorActionPreference = 'Stop'
$source = (Get-Item -LiteralPath $PackageDirectory).FullName
$dest = [IO.Path]::GetFullPath($OutputFile)
if (Test-Path -LiteralPath $dest) { throw "请指定新的文件名，目标已存在 $dest" }
$root = Split-Path $PSScriptRoot -Parent
$version = [regex]::Match((Get-Content "$root/Cargo.toml" -Raw), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value
if (!$version) {throw '缺少产品版本号'}
$work = Join-Path $root 'target/single-exe'
New-Item -ItemType Directory -Path $work -Force | Out-Null
$archives = @(Get-ChildItem -LiteralPath $source -File -Filter 'BatteryHub-source-*.zip')
if ($archives.Count -ne 1 -or $archives[0].Name -notmatch '^BatteryHub-source-[a-f0-9]+\.zip$') {
    throw '发行目录中应有一份 BatteryHub 源码包'
}
# 只收录发行清单中的文件，避免混入本机账号和剪贴板记录。
$files = @('daozai-lite.exe','BatteryHub.exe','LICENSE','THIRD_PARTY_NOTICES.txt',
    'BatteryHub-GPL-3.0.txt','BatteryHub-build-fix.patch',$archives[0].Name)
$entries = foreach ($name in $files) {
    $item = Get-Item -LiteralPath (Join-Path $source $name)
    if (!$item.Length) {throw "缺少内容 $name"}
    if ($name.EndsWith('.exe')) {
        & "$PSScriptRoot/check-runtime.ps1" -Executable $item.FullName | Out-Host
    }
    '("' + $name + '", include_bytes!(concat!(env!("LINGDONGXIA_INPUT"), "/' + $name + '"))),'
}
$utf8 = [Text.UTF8Encoding]::new($false)
$old = @($env:LINGDONGXIA_INPUT,$env:LINGDONGXIA_BUNDLE,$env:LINGDONGXIA_MANIFEST)
Push-Location $root
try {
    $env:LINGDONGXIA_INPUT = $source
    $env:LINGDONGXIA_MANIFEST = Join-Path $work 'files.rs'
    [IO.File]::WriteAllText($env:LINGDONGXIA_MANIFEST, ("&[","$($entries -join [Environment]::NewLine)","]" -join [Environment]::NewLine),$utf8)
    $hashes = foreach ($name in $files) { (Get-FileHash -LiteralPath (Join-Path $source $name)).Hash }
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $id = [BitConverter]::ToString($sha.ComputeHash($utf8.GetBytes($hashes -join ''))).Replace('-','').Substring(0,16) }
    finally { $sha.Dispose() }
    $env:LINGDONGXIA_BUNDLE = "v$version-$id"
    $rc = Get-Content 'app.rc' -Raw -Encoding UTF8
    $rc = $rc -replace '\d+,\d+,\d+,0', (($version -replace '\.',',') + ',0') -replace '"\d+\.\d+\.\d+"', ('"'+$version+'"')
    [IO.File]::WriteAllText("$work/single.rc",$rc.Replace('daozai.exe','灵动匣.exe'),$utf8)
    & rc.exe /nologo /fo "$work/single.res" "$work/single.rc"
    if ($LASTEXITCODE) {throw '编译图标资源失败'}
    $flags = @('--edition=2021','--target','x86_64-pc-windows-msvc','-C','target-feature=+crt-static',
        '-C','opt-level=s','-C','strip=symbols','-C','link-arg=/PDBALTPATH:%_PDB%','scripts/single-exe.rs')
    & rustc @flags --test -o "$work/check.exe"
    if ($LASTEXITCODE) {throw '编译测试失败'}
    & "$work/check.exe"
    if ($LASTEXITCODE) {throw '启动器测试失败'}
    & rustc @flags -C panic=abort -C "link-arg=$work/single.res" -o "$work/single.exe"
    if ($LASTEXITCODE) {throw '编译启动器失败'}
    & "$PSScriptRoot/check-runtime.ps1" -Executable "$work/single.exe"
    [IO.File]::Copy("$work/single.exe",$dest,$false)
    Write-Output "已打包 $dest"
    Write-Output "缓存目录 LingdongXia\$env:LINGDONGXIA_BUNDLE"
} finally {
    Pop-Location
    $env:LINGDONGXIA_INPUT,$env:LINGDONGXIA_BUNDLE,$env:LINGDONGXIA_MANIFEST = $old
}
