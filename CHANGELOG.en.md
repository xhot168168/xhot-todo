# Changelog

[简体中文](./CHANGELOG.md) | English

## 0.1.3 · 2026-12-30

- Windows: no more window shadow or white line on top when XHot is tucked into the edge of the screen.

## 0.1.2 · 2026-12-28

- When the window isn't pinned and you've been away for 15 seconds, it gets sucked into the left or right edge of the screen, leaving only XHot's head peeking out. Click it to bring the window back.
- XHot's eyes now match the icon: a circle and a check mark.
- XHot also drops in from the top on launch and when you switch languages, landing just ahead of the letters.
- XHot now lifts letters overhead as you type them, including while an input method is composing, instead of waiting for Space or Enter.
- A data file that can't be read for the moment is left in place instead of being moved aside as damaged. Changes that failed to save are tried again when you close the window or quit.
- Fixed memory slowly growing while the window stayed hidden. If you type past midnight, the list moves on to the new day once you finish.
- Windows: if the tray icon can't be created, closing the window now really quits.

## 0.1.1 · 2026-12-27

- The hill of characters now pours in from the top when the app opens, just as it does when you switch languages.
- Closing the window hides it and the app keeps running. On macOS, click the Dock icon to bring it back. On Windows, click the new tray icon, or right-click it to quit.
- The maximize button is gone, and the window can be at most 1032×1376.
- Windows: the title bar tools moved to the left, and the 中 / EN label is lighter.
- macOS: memory use while the hill and XHot are moving dropped from about 230 MB to about 38 MB (measured on an M3 Max). It still rises briefly at launch and while you work with the list.

## 0.1.0 · 2026-12-27

First release.

- Plan tasks by day, with a ring on the week strip showing how much of each day is done.
- Check off a task and its characters drop one by one onto the hill. Undo if you misclicked.
- Stir the hill with your mouse. XHot blinks, looks around, and wanders about picking up characters.
- Drag to reorder, Chinese and English, light and dark, 8 accent colors, and keep on top.
