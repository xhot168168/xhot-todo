# 在 Windows 上装一遍、打开、截图、再卸载，确认安装包能用。只给 CI 用：会动当前用户的 xhot-todo 数据。
#   pwsh tools/smoke_windows.ps1 <安装包> <截图存放目录>
param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Shots)
$ErrorActionPreference = 'Stop'

function Assert([bool]$ok, [string]$what) {
    if (-not $ok) { throw "不符合预期：$what" }
    "通过：$what"
}

function Save-Screen([string]$name) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = [System.Drawing.Bitmap]::new($area.Width, $area.Height)
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
    $image.Save((Join-Path $Shots $name))
}

$Setup = (Resolve-Path $Setup).Path
$Shots = (New-Item -ItemType Directory -Force $Shots).FullName
$dir = "$env:LOCALAPPDATA\Programs\xhot-todo"
$exe = "$dir\xhot-todo.exe"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\XHot Todo.lnk"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\xhot-todo'
$data = "$env:APPDATA\xhot-todo\data.json"
if (Test-Path $data) { throw "已经有任务数据，不覆盖：$data" }

$install = Start-Process $Setup '/S' -Wait -PassThru
Assert ($install.ExitCode -eq 0) '静默安装'
Assert ((Test-Path $exe) -and (Test-Path $link) -and (Test-Path $key)) '程序、开始菜单、卸载信息都在'
Assert ((Get-ItemProperty $key).DisplayName -eq 'XHot Todo') '卸载列表里的名字'
$info = (Get-Item $exe).VersionInfo
Assert ($info.ProductName -eq 'XHot Todo' -and $info.ProductVersion) "版本信息 $($info.ProductVersion)"

# 先放几条任务，截图里能看到字形和排版
$today = Get-Date -Format 'yyyy-MM-dd'
$tasks = @(
    @{ id = 1; title = '写周报，发给产品组'; date = $today; done_at = $null }
    @{ id = 2; title = 'Design review 下周三，准备好 the new onboarding flow'; date = $today; done_at = $null }
    @{ id = 3; title = '整理三季度的数据表格，核对每一项预算和实际支出，再把差异超过百分之五的条目单独列出来'; date = $today; done_at = $null }
    @{ id = 4; title = '买牛奶和鸡蛋 🥛'; date = $today; done_at = "${today}T00:00:00Z" }
)
$content = @{ version = 1; tasks = $tasks; settings = @{ lang = 'zh'; appearance = 'light' } }
New-Item -ItemType Directory -Force (Split-Path $data) | Out-Null
[System.IO.File]::WriteAllText($data, ($content | ConvertTo-Json -Depth 5))

$app = Start-Process $exe -PassThru
Start-Sleep 15
Save-Screen 'running.png'
$app.Refresh()
Assert (-not $app.HasExited) '启动 15 秒后仍在运行'
Assert ($app.MainWindowHandle -ne 0 -and $app.MainWindowTitle -eq 'XHot Todo') "有窗口，标题「$($app.MainWindowTitle)」"
$linked = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($exe)) -match '(?i)vcruntime140\.dll'
Assert (-not $linked) '不依赖 VC++ 运行库'

$again = Start-Process $Setup '/S' -Wait -PassThru
Assert ($again.ExitCode -ne 0 -and (Test-Path $exe)) '程序运行时不覆盖安装'

$app.CloseMainWindow() | Out-Null
Start-Sleep 3
$app.Refresh()
Assert (-not $app.HasExited -and $app.MainWindowHandle -eq 0) '关闭窗口后藏起来，程序仍在运行'
Start-Process $exe
Start-Sleep 3
$app.Refresh()
Assert (-not $app.HasExited -and $app.MainWindowHandle -ne 0) '再次打开时窗口回来'
Save-Screen 'reopened.png'
Assert (@(Get-Process xhot-todo).Count -eq 1) '没有多开一个'
# 换到别的程序，等它趴到屏幕边缘；看截图里有没有阴影和白线
$other = Start-Process notepad -PassThru
Start-Sleep 20
Save-Screen 'perched.png'
$app.Refresh()
Assert (-not $app.HasExited) '离开后仍在运行'
$other.Kill()
# 真正退出要从托盘菜单选，脚本里直接结束
$app.Kill()
$app.WaitForExit()
Assert ((Get-Content $data -Raw -Encoding utf8) -match '写周报') '任务数据还在'

Start-Process "$dir\uninstall.exe" '/S' -Wait
# 卸载程序会把自己拷到临时目录再执行，要等它真正做完
for ($i = 0; $i -lt 30 -and (Test-Path $dir); $i++) { Start-Sleep 1 }
Assert (-not (Test-Path $dir) -and -not (Test-Path $link) -and -not (Test-Path $key)) '卸载干净'
Assert (Test-Path $data) '卸载后保留任务数据'
