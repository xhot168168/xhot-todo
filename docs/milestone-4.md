# 里程碑 4：打包

2026-12-27。三个安装包都已打好并运行过。Windows 包在 GitHub 的 Windows Server 2025 上打包和试用，还没有在普通电脑上用过。

## 安装包

| 平台 | 文件 | 大小 |
|---|---|---|
| macOS 12 及以上，Apple 芯片 | `xhot-todo-0.1.0-macos-apple-silicon.dmg` | 3.6 MB |
| macOS 12 及以上，Intel | `xhot-todo-0.1.0-macos-intel.dmg` | 4.2 MB |
| Windows 10 及以上，x64 | `xhot-todo-0.1.0-windows-x64-setup.exe` | 4.5 MB |

产物在 `target/dist`，不进仓库。版本号只写在 `Cargo.toml` 里，其他地方都从它读取。

## 怎么打

macOS（一台机器就能打两个）：

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
tools/package_macos.sh
```

Windows（需要 Rust、含 Windows SDK 的 Visual Studio 生成工具、Python 3、NSIS 3）：

```powershell
pwsh tools/package_windows.ps1
```

Windows 包不能在 Mac 上打：GPUI 发布版的着色器要用 Windows SDK 里的 `fxc.exe` 编译。
没有 Windows 机器时，用 `.github/workflows/windows.yml` 打：推送 `v` 开头的标签时会运行；
工作流进了默认分支后，也能在 Actions 页面手动运行。它会跑测试、打包，再把安装包装一遍试用
（`tools/smoke_windows.ps1`），产出安装包和截图供下载，不会发布。

## 安装时的提示

v1 不做代码签名，所以从网上下载后，第一次打开会被系统拦一下：

- **macOS**：先尝试打开一次，再到「系统设置 → 隐私与安全性」点「仍要打开」。
- **Windows**：SmartScreen 提示时点「更多信息 → 仍要运行」。

## 几个决定

- 应用名是 XHot Todo，用在窗口、菜单、开始菜单和安装界面；程序文件、数据目录、应用标识和安装包文件名仍是 xhot-todo，升级后数据不受影响。
- macOS 包用临时签名。没有开发者身份，但 Apple 芯片要求程序必须有签名才能运行。
- Windows 装到当前用户目录，不需要管理员权限；程序正在运行时会提示先关闭；卸载时保留任务数据。
- Windows 程序自带 C 运行库，没装过 VC++ 运行库的电脑也能打开。
- 安装包附带第三方许可证全文，由 `tools/third_party_licenses.py` 生成；出现没确认过的许可证时打包会失败。
- 打包时去掉程序里的本机路径，不把打包者的用户名带出去；macOS 的脚本会检查，有残留就失败。
- 开场的山按字体的字形大小校准字数：雅黑的字比苹方大，不校准的话 Windows 上的山会偏高。
- 会旋转的小图四周留透明边，画的时候只露出内容那一块。GPUI 的图集不留间隙，不这样做，普通分辨率的屏幕上会混进隔壁图案的碎点。

## 验证

| 项 | 结果 |
|---|---|
| 从 dmg 里取出后启动，Apple 芯片包 | 正常 |
| 从 dmg 里取出后启动，Intel 包 | 正常，在 Apple 芯片上通过 Rosetta 运行 |
| 自动化测试，Intel 目标 | 90 项通过 |
| 签名完整性、最低系统版本、架构 | 符合预期 |
| 自动化测试，Windows | 90 项通过 |
| Windows 安装、启动、关闭、卸载 | 正常；运行时不覆盖安装，卸载后任务数据还在 |
| Windows 上的字形、两行标题、文字山、XHot、任务栏图标 | 看过一张截图，正常 |

## 还没验证

- Windows：没有在 Windows 10 / 11 的普通电脑上跑过；动画帧率、中文输入法、置顶、高分屏、安装界面都没有验证。
- Intel 包没有在真正的 Intel Mac 上跑过。
- 最低系统 macOS 12 只是编译设置，没有在旧系统上跑过。
- 没有实测系统拦截未签名程序的提示：打包用的 Mac 关闭了这项检查。
