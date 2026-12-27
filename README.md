<p align="center">简体中文 | <a href="./README.en.md">English</a></p>

<p align="center">
  <img src="./assets/readme/hero.svg" width="100%" alt="XHot Todo：只管今天要做的几件事的桌面待办。动画里勾掉「回复客户邮件」，六个字一个个掉下来，落在文字山上。">
</p>

<p align="center">
  <a href="#下载">下载</a> ·
  <a href="#怎么用">怎么用</a> ·
  <a href="#更新记录">更新记录</a> ·
  <a href="#赞助">赞助</a>
</p>

XHot Todo 是一个单窗口的桌面待办，支持 macOS 和 Windows，只记某一天要做的几件事。

勾掉一件事，删除线从左往右划过，文字一个个掉下来，堆进窗口底部的文字山，列表里留下灰色的字。山顶站着 XHot，我的个人IP形象，后续都会以该IP形象做更多有趣的产品。

<p align="center">
  <img src="./assets/readme/steps.png" width="100%" alt="完成一件事的三步：勾掉后删除线划过去；文字被一个个戳落；堆进山里，点错了可以撤销。">
</p>

## 怎么用

- **记一件事**：点「添加 +」，回车保存，接着写下一条。
- **做完了**：点圆圈或文字。点错了，再点一下，或点 XHot 头顶的撤销按钮，字会飞回原处。
- **换一天**：点周条上的日期。圆环是那天的完成度，过去的日子只能看，不能改。
- **排先后**：按住任务上下拖动。
- **玩一会儿**：用鼠标搅一搅文字山。没人理的时候，XHot 会自己眨眼、张望、走动捡字。

标题栏里可以切换中文和英文、浅色和深色、8 种主题色，也可以把窗口置顶。关掉窗口只是藏起来：macOS 点程序坞图标、Windows 点托盘图标就能再打开。

## 下载

当前版本 0.1.1，点击按钮直接下载：

<p align="center">
  <a href="https://github.com/xhot168168/xhot-todo/releases/download/v0.1.1/xhot-todo-0.1.1-macos-apple-silicon.dmg"><img src="./assets/readme/download-macos-apple-silicon.svg" width="32%" alt="下载 macOS 版，Apple 芯片，dmg，3.6 MB"></a>
  <a href="https://github.com/xhot168168/xhot-todo/releases/download/v0.1.1/xhot-todo-0.1.1-macos-intel.dmg"><img src="./assets/readme/download-macos-intel.svg" width="32%" alt="下载 macOS 版，Intel，dmg，4.2 MB"></a>
  <a href="https://github.com/xhot168168/xhot-todo/releases/download/v0.1.1/xhot-todo-0.1.1-windows-x64-setup.exe"><img src="./assets/readme/download-windows.svg" width="32%" alt="下载 Windows 版，64 位，exe，4.5 MB"></a>
</p>

需要 macOS 12 或 Windows 10 及以上。不确定 Mac 是哪种芯片，点屏幕左上角的苹果菜单 →「关于本机」查看。

- **macOS**：首次启动时右键点击应用，选择「打开」，如果 macOS 仍然拦截，请前往「系统设置 → 隐私与安全性」点「仍要打开」。
- **Windows**：SmartScreen 提示时点「更多信息 → 仍要运行」。

## 更新记录

**0.1.1**（2026-12-27）

- 打开时，文字山从窗口顶上倒下来。
- 关闭窗口改为隐藏，Windows 新增托盘图标；去掉最大化按钮，限制窗口最大尺寸。
- Windows 标题栏的工具移到左侧。
- macOS 上文字山和 XHot 活动时，内存占用从约 230 MB 降到约 38 MB（在 M3 Max 上测得）。

从 0.1.0 升级，先退出程序再安装，任务数据会保留。所有版本见[更新记录](./CHANGELOG.md)。

## 赞助

XHot Todo 免费、开源，没有广告。

如果它让你划掉待办的那一下多了点开心，欢迎给 XHot 添把柴，每一份都会变成继续打磨它的动力。或者点个 Star，把它推荐给朋友，同样是在帮忙。

<p align="center">
  <img src="./assets/readme/sponsor-wechat.png" width="300" alt="微信赞助码，收款方 OK XHot。请用微信扫一扫。">
</p>

<p align="center">谢谢你，火苗会烧得更旺一点🔥。</p>

## 许可

代码以 [Apache-2.0](./LICENSE) 授权。XHot 形象和图标[不在授权范围内](./assets/brand/LICENSE.md)，发布自己的版本时请换成你自己的。
