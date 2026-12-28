<p align="center"><a href="./README.md">简体中文</a> | English</p>

<p align="center">
  <img src="./assets/readme/hero-en.svg" width="100%" alt="XHot Todo: a desktop to-do list for the few things that matter today. In the animation, “Buy tea” is checked off and its six letters drop one by one onto a hill of letters.">
</p>

<p align="center">
  <a href="#download">Download</a> ·
  <a href="#how-to-use">How to use</a> ·
  <a href="#changelog">Changelog</a> ·
  <a href="#sponsor">Sponsor</a>
</p>

XHot Todo is a single-window desktop to-do list for macOS and Windows. It keeps track of just the few things you want to get done on a given day.

Check off a task and a line strikes through it from left to right. Its characters drop one by one onto the hill at the bottom of the window, leaving gray text in the list. On top of the hill stands XHot, my original character, who will star in more fun projects to come.

<p align="center">
  <img src="./assets/readme/steps-en.png" width="100%" alt="Finishing a task in three steps: check it off and a line strikes through it; its characters are knocked loose one by one; they pile up on the hill, and you can undo a misclick.">
</p>

## How to use

- **Add a task**: click “Add +”, press Enter to save, and keep typing the next one.
- **Finish a task**: click the circle or the text. Misclicked? Click it again, or use the undo button above XHot's head, and the characters fly back into place.
- **Change the day**: click a date on the week strip. The ring shows how much of that day is done. Past days are read-only.
- **Reorder**: press and drag a task up or down.
- **Play**: stir the hill with your mouse. Left alone, XHot blinks, looks around, and wanders about picking up characters.

From the title bar you can switch between Chinese and English, light and dark, and 8 accent colors, or keep the window on top. Closing the window only hides it: click the Dock icon on macOS or the tray icon on Windows to bring it back.

## Download

The current version is 0.1.2. Click a button to download:

<p align="center">
  <a href="https://github.com/xhot168168/xhot-todo/releases/download/v0.1.2/xhot-todo-0.1.2-macos-apple-silicon.dmg"><img src="./assets/readme/download-macos-apple-silicon-en.svg" width="32%" alt="Download for macOS, Apple silicon, dmg, 3.6 MB"></a>
  <a href="https://github.com/xhot168168/xhot-todo/releases/download/v0.1.2/xhot-todo-0.1.2-macos-intel.dmg"><img src="./assets/readme/download-macos-intel-en.svg" width="32%" alt="Download for macOS, Intel, dmg, 4.2 MB"></a>
  <a href="https://github.com/xhot168168/xhot-todo/releases/download/v0.1.2/xhot-todo-0.1.2-windows-x64-setup.exe"><img src="./assets/readme/download-windows-en.svg" width="32%" alt="Download for Windows, 64-bit, exe, 4.5 MB"></a>
</p>

Requires macOS 12 or Windows 10, or later. Not sure which chip your Mac has? Open the Apple menu in the top-left corner and choose “About This Mac”.

- **macOS**: the first time, right-click the app and choose “Open”. If macOS still blocks it, go to “System Settings → Privacy & Security” and click “Open Anyway”.
- **Windows**: if SmartScreen appears, click “More info → Run anyway”.

## Changelog

**0.1.2** (2026-12-28)

- When the window isn't pinned and you've been away for 15 seconds, it gets sucked into the left or right edge of the screen, leaving only XHot's head peeking out. Click it to bring the window back.
- XHot's eyes now match the icon: a circle and a check mark. It also drops in from the top on launch and when you switch languages.
- XHot lifts letters overhead as you type them, including while an input method is composing.
- Saving is more robust, and memory no longer grows slowly while the window stays hidden.

To upgrade from an earlier version, quit the app before installing. Your tasks are kept. See the [changelog](./CHANGELOG.en.md) for all versions.

## Sponsor

XHot Todo is free and open source, with no ads.

If it makes crossing things off a little more fun, you're welcome to add some fuel to XHot's fire. Every bit helps keep the project going. Starring the repo or telling a friend helps just as much.

<p align="center">
  <img src="./assets/readme/sponsor-wechat.png" width="300" alt="WeChat sponsor code, payable to OK XHot. Scan it with WeChat.">
</p>

<p align="center">Scan with WeChat. Thank you, the flame will burn a little brighter 🔥.</p>

## License

The code is licensed under [Apache-2.0](./LICENSE). The XHot character and icons are [not covered by that license](./assets/brand/LICENSE.md), so please replace them with your own if you publish your own version.
