# 打 Windows x64 安装包，放到 target/dist。只能在 Windows 上运行：GPUI 的着色器要用 Windows SDK 里的 fxc 编译。
#   pwsh tools/package_windows.ps1
# 需要 Rust、Visual Studio 生成工具（含 Windows SDK）、Python 3 和 NSIS 3。
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
Set-Location (Join-Path $PSScriptRoot '..')

function Invoke-Checked([scriptblock]$command) {
    & $command
    if ($LASTEXITCODE -ne 0) { throw "失败（$LASTEXITCODE）：$command" }
}

$maxBytes = 10000000
$triple = 'x86_64-pc-windows-msvc'
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"$')[0].Matches[0].Groups[1].Value
$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) { $makensis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe" }
if (-not (Test-Path $makensis)) { throw '找不到 makensis，请先安装 NSIS 3' }

# 报错信息里会带源码路径，别把打包的人的用户名发出去。
$remap = "target.$triple.rustflags=['--remap-path-prefix=$HOME=~', '--remap-path-prefix=$PWD=xhot-todo']"
Invoke-Checked { cargo build --release --locked --target $triple --config $remap }

# makensis 会切到脚本所在目录，所以都用绝对路径。
$dist = (New-Item -ItemType Directory -Force target/dist).FullName
$exe = (Resolve-Path "target/$triple/release/xhot-todo.exe").Path
$licenses = Join-Path $dist 'THIRD-PARTY-LICENSES.txt'
$setup = Join-Path $dist "xhot-todo-$version-windows-x64-setup.exe"
# 让 Python 自己写文件：用 PowerShell 重定向可能改掉编码。
Invoke-Checked { cmd /c "python tools\third_party_licenses.py $triple > `"$licenses`"" }
Invoke-Checked {
    & $makensis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" "/DEXE=$exe" `
        "/DLICENSES=$licenses" "/DOUTPUT=$setup" packaging/windows/installer.nsi
}
Remove-Item $licenses

$bytes = (Get-Item $setup).Length
'{0}  {1:N1} MB' -f $setup, ($bytes / 1e6)
if ($bytes -gt $maxBytes) { throw '超过 10 MB' }
