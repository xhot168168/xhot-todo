#!/usr/bin/env python3
"""生成 README 顶部的动画图 assets/readme/hero.svg 和英文版 hero-en.svg。只在 macOS 上运行（文字轮廓用系统的苹方）。

    python3 design/readme-hero/build.py

pile.tsv 和 pile-en.tsv 是应用里真实的中文、英文文字山：字、中心、角度、字号、图块边长、轮廓。
没有动画时（不支持，或系统开了「减少动态效果」）显示的是掉完字的那一刻。
"""
import math
import re
import subprocess
from pathlib import Path

HERE = Path(__file__).parent
OUT = HERE.parents[1] / "assets/readme"
W, H, LOOP = 1200, 620, 6.0
BACK, TEXT, MUTED, DONE, ACCENT = "#CFE0DE", "#1B1B1A", "#3F5654", "#879593", "#0E7A7A"

SIZE = 60
# 两种语言的文字。任务去掉空格后都是六个字，对应 LANDINGS 的六个落点
WORDS = {
    "zh": {
        "file": "hero.svg",
        "pile": "pile.tsv",
        "task": "回复客户邮件",
        "lines": ("做完一件事，", "让它", "掉下来，堆成山"),
        "about": "只管「今天要做的几件事」的桌面待办",
        "meta": "macOS · Windows　｜　Rust + GPUI",
        "title": "XHot Todo：做完一件事，让它掉下来，堆成山",
        "desc": "动画：勾掉「回复客户邮件」，删除线划过，六个字一个个掉下来，落在文字山上，山顶的小火苗 XHot 笑了。",
    },
    "en": {
        "file": "hero-en.svg",
        "pile": "pile-en.tsv",
        "task": "Buy tea",
        "lines": ("Finish a task,", "watch it ", "fall and pile up"),
        "about": "A desktop to-do list for the few things that matter today",
        "meta": "macOS · Windows  |  Rust + GPUI",
        "title": "XHot Todo: finish a task, watch it fall and pile up",
        "desc": "Animation: “Buy tea” is checked off, a line strikes through it, and its six letters drop one by one onto a hill of letters. XHot, the little flame on top, smiles.",
    },
}
ROW_X, ROW_Y = 694, 132  # 任务文字的左边和中线
RING = (656, ROW_Y, 23)
ZOOM, LEFT = 1.62, 592  # 山放大几倍，左边在哪
XHOT = 2.6  # XHot 放大几倍
SMALL = 30 / SIZE  # 掉到山上后缩到多大
CLICK, STRIKE, FADE = 1.1, (1.4, 2.2), 4.8
LANDINGS = [-200, -146, -92, 94, 146, 202]  # 六个字落在山顶左右多远


def n(v):
    return f"{v:.2f}".rstrip("0").rstrip(".").replace("-0.", "-.").lstrip("0") or "0"


def outlines(rows):
    text = "".join("\t".join(map(str, r)) + "\n" for r in rows)
    done = subprocess.run(["swift", HERE / "outline.swift"], input=text, capture_output=True, text=True, check=True)
    result = {}
    for line in done.stdout.splitlines():
        key, width, xs, paths = line.split("\t")
        result[key] = (float(width), [float(x) for x in xs.split(",")], paths.split("|"))
    return result


class Motion:
    """收集关键帧。时刻以秒计，换算成一轮的百分比。"""

    def __init__(self):
        self.css = []

    def add(self, name, frames, ease="linear"):
        body = "".join(f"{n(t / LOOP * 100)}%{{{css}}}" for t, css in frames)
        self.css.append(f"@keyframes {name}{{{body}}}")
        self.css.append(f".{name}{{animation:{name} {n(LOOP)}s {ease} infinite}}")


def build(word):
    art = outlines([
        ("task", "PingFangSC-Medium", SIZE, 0, word["task"]),
        ("name", ".bold", 58, -1.2, "XHot Todo"),
        ("line1", "PingFangSC-Semibold", 42, 0, word["lines"][0]),
        ("line2a", "PingFangSC-Semibold", 42, 0, word["lines"][1]),
        ("line2b", "PingFangSC-Semibold", 42, 0, word["lines"][2]),
        ("about", "PingFangSC-Regular", 23, 0, word["about"]),
        ("meta", "PingFangSC-Regular", 20, 0, word["meta"]),
    ])
    motion = Motion()

    def words(key, x, y, color):
        _, xs, paths = art[key]
        inner = "".join(f'<path transform="translate({n(dx)})" d="{d}"/>' for dx, d in zip(xs, paths))
        return f'<g transform="translate({x} {y})" fill="{color}">{inner}</g>'

    # 山
    defs, uses, tops, seen = [], [], [], {}
    lines = (HERE / word["pile"]).read_text().splitlines()
    peak_x, peak = map(float, re.findall(r"[\d.]+", lines[0]))
    for line in lines[1:]:
        ch, x, y, angle, size, side, svg = line.split("\t")
        side, k = float(side) * 1000, float(size) * ZOOM / 1000
        x, y = LEFT + float(x) * ZOOM, H + (float(y) - 720) * ZOOM
        if ch not in seen:
            seen[ch] = f"g{len(seen)}"
            mx, my = map(float, re.search(r"matrix\(1 0 0 -1 (\S+) (\S+)\)", svg).groups())
            path = re.search(r' d="([^"]+)"', svg)[1]
            path = re.sub(r"\d+\.\d+", lambda m: str(round(float(m[0]))), path)
            defs.append(f'<path id="{seen[ch]}" transform="matrix(1 0 0 -1 {n(mx - side / 2)} {n(my - side / 2)})" d="{path}"/>')
        uses.append(f'<use href="#{seen[ch]}" transform="translate({n(x)} {n(y)})rotate({n(math.degrees(float(angle)))})scale({k:.4f})"/>')
        tops.append((x, y - 0.42 * float(size) * ZOOM))
    peak_x, peak_y = LEFT + peak_x * ZOOM, H - peak * ZOOM

    # 任务文字：灰字留在原位，黑字掉下去
    width, xs, paths = art["task"]
    base = ROW_Y + SIZE * 0.36
    grey, black = [], []
    letters = [(dx, end - dx, d) for dx, end, d in zip(xs, [*xs[1:], width], paths) if d]
    assert len(letters) == len(LANDINGS)
    for i, (dx, wide, d) in enumerate(letters):
        sx = ROW_X + dx + wide / 2
        hit = STRIKE[0] + (STRIKE[1] - STRIKE[0]) * (dx + SIZE * 0.35) / width
        grey.append(f'<path class="r{i}" transform="translate({n(ROW_X + dx)} {n(base)})" d="{d}"/>')
        motion.add(f"r{i}", [(0, "opacity:0"), (hit, "opacity:0"), (hit + 0.05, "opacity:1"), (FADE, "opacity:1"), (FADE + 0.45, "opacity:0"), (LOOP, "opacity:0")])
        ex = peak_x + LANDINGS[i]
        ey = min(t for x, t in tops if abs(x - ex) < 15) - SIZE * SMALL * 0.36
        spin = [-1, 1, -1, 1, 1, -1][i] * (360 + [20, 12, 24, 16, 24, 14][i])
        kick, fall, bounce = 230.0, 0.92, 0.26
        gravity = 2 * (ey - ROW_Y + kick * fall) / fall**2

        def pose(x, y, angle, scale, opacity=1):
            return f"transform:translate({n(x)}px,{n(y)}px)rotate({n(angle)}deg)scale({scale:.3f});opacity:{opacity}"

        frames = [(0, pose(sx, ROW_Y, 0, 1)), (hit, pose(sx, ROW_Y, 0, 1))]
        for step in range(1, 15):
            u = step / 14
            t = u * fall
            frames.append((hit + t, pose(sx + (ex - 7 * (1 if ex > peak_x else -1) - sx) * u, ROW_Y - kick * t + gravity * t * t / 2, spin * 0.9 * u, 1 + (SMALL - 1) * u)))
        for step in range(1, 7):
            u = step / 6
            side = 1 if ex > peak_x else -1
            frames.append((hit + fall + bounce * u, pose(ex - 7 * side * (1 - u), ey - 15 * 4 * u * (1 - u), spin * (0.9 + 0.1 * u), SMALL)))
        frames += [(FADE, pose(ex, ey, spin, SMALL)), (FADE + 0.55, pose(ex, ey + 30, spin, SMALL, 0)), (FADE + 0.56, pose(sx, ROW_Y, 0, 1, 0)), (LOOP - 0.1, pose(sx, ROW_Y, 0, 1)), (LOOP, pose(sx, ROW_Y, 0, 1))]
        motion.add(f"f{i}", frames)
        still = f"translate({n(ex)} {n(ey)})rotate({spin % 360})scale({SMALL:.3f})"
        black.append(f'<g class="f{i}" transform="{still}"><path transform="translate({n(-wide / 2)} {n(base - ROW_Y)})" d="{d}"/></g>')

    # 圆圈、删除线、光标
    x, y, r = RING
    motion.add("tick", [(0, "transform:scale(0)"), (CLICK, "transform:scale(0)"), (CLICK + 0.16, "transform:scale(1.12)"), (CLICK + 0.28, "transform:scale(1)"), (FADE, "transform:scale(1);opacity:1"), (FADE + 0.45, "transform:scale(1);opacity:0"), (LOOP, "transform:scale(0);opacity:0")])
    motion.add("mark", [(0, "stroke-dashoffset:40"), (CLICK + 0.1, "stroke-dashoffset:40"), (CLICK + 0.32, "stroke-dashoffset:0"), (LOOP, "stroke-dashoffset:0")])
    motion.add("line", [(0, "transform:scaleX(0)"), (STRIKE[0], f"transform:scaleX(0);stroke:{TEXT}"), (STRIKE[1], f"transform:scaleX(1);stroke:{TEXT}"), (STRIKE[1] + 0.3, f"transform:scaleX(1);stroke:{DONE}"), (FADE, f"transform:scaleX(1);stroke:{DONE};opacity:1"), (FADE + 0.45, f"transform:scaleX(1);stroke:{DONE};opacity:0"), (LOOP, "transform:scaleX(0);opacity:0")])
    at = lambda dx, dy, s, o: f"transform:translate({x + dx}px,{y + dy}px)scale({s});opacity:{o}"
    motion.add("hand", [(0, at(120, 120, 1, 0)), (0.35, at(120, 120, 1, 0)), (0.55, at(84, 84, 1, 1)), (0.98, at(4, 5, 1, 1)), (CLICK, at(4, 5, 0.86, 1)), (CLICK + 0.14, at(4, 5, 1, 1)), (1.55, at(14, 40, 1, 1)), (1.85, at(24, 70, 1, 0)), (LOOP, at(120, 120, 1, 0))], "ease-in-out")

    # XHot
    motion.add("blink", [(0, "transform:scaleY(1)"), (0.3, "transform:scaleY(1)"), (0.4, "transform:scaleY(.08)"), (0.52, "transform:scaleY(1)"), (LOOP, "transform:scaleY(1)")])
    motion.add("ok", [(0, "opacity:1"), (2.2, "opacity:1"), (2.22, "opacity:0"), (4.6, "opacity:0"), (4.62, "opacity:1"), (LOOP, "opacity:1")])
    motion.add("smile", [(0, "opacity:0"), (2.2, "opacity:0"), (2.22, "opacity:1"), (4.6, "opacity:1"), (4.62, "opacity:0"), (LOOP, "opacity:0")])
    source = (HERE.parents[1] / "src/ui/xhot.rs").read_text()
    shape = lambda name: re.search(rf'const {name}_SVG: &str = art!\(.*?r##"(.*?)"##', source, re.S)[1]
    flame = re.search(r' d="([^"]+)"', shape("BODY"))[1]
    recolor = lambda svg: svg.replace("#000", "#fff")
    unit = 37.6 / 900 * XHOT
    head = f"translate({n(peak_x)} {n(peak_y - 33.8 * XHOT)})scale({unit:.4f})translate(-512 -510)"
    limbs = "M0-18V-8.5M0-8.5L-4-4.4-3.8 0M0-8.5L4-4.4 3.8 0M0-16.5L-6-13.6-6.5-9M0-16.5L6-13.6 6.5-9"
    logo = (HERE.parents[1] / "assets/brand/logo.svg").read_text()
    marks = "".join(re.findall(r"<circle[^>]+/>|<path d=\"M556[^>]+/>", logo))
    fire = '<use href="#flame"/><g clip-path="url(#inside)"><use href="#flame" fill="none" stroke="#a1a1a6" stroke-width="56" filter="url(#soft)"/></g>'

    css = "".join(motion.css) + "@media(prefers-reduced-motion:reduce){*{animation:none!important}}"
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-labelledby="title desc">
<title id="title">{word["title"]}</title>
<desc id="desc">{word["desc"]}</desc>
<!-- 由 design/readme-hero/build.py 生成，请改脚本，不要直接改这里。 -->
<style>{css}</style>
<defs><path id="flame" d="{flame}"/><clipPath id="inside"><use href="#flame"/></clipPath><filter id="soft" filterUnits="userSpaceOnUse" x="62" y="0" width="900" height="1060" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="20"/></filter><clipPath id="board"><rect width="{W}" height="{H}" rx="24"/></clipPath>{"".join(defs)}</defs>
<g clip-path="url(#board)"><rect width="{W}" height="{H}" fill="{BACK}"/>
<g id="intro"><g transform="translate(64 104)scale({84 / 900:.4f})translate(-62 -60)">{fire}{marks}</g>
{words("name", 166, 167, TEXT)}{words("line1", 64, 276, TEXT)}{words("line2a", 64, 333, TEXT)}{words("line2b", n(64 + art["line2a"][0]), 333, ACCENT)}{words("about", 64, 400, MUTED)}{words("meta", 64, 471, MUTED)}</g>
<g id="task"><circle cx="{x}" cy="{y}" r="{r - 1.5}" fill="none" stroke="{MUTED}" stroke-width="3"/>
<g transform="translate({x} {y})"><g class="tick"><circle r="{r}" fill="{ACCENT}"/><path class="mark" d="M-10 1-3 8 10-7" fill="none" stroke="#fff" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round" stroke-dasharray="40"/></g></g>
<g fill="{DONE}">{"".join(grey)}</g>
<g transform="translate({ROW_X - 4} {ROW_Y})"><path class="line" d="M0 0H{n(width + 8)}" stroke="{DONE}" stroke-width="4"/></g></g>
<g id="pile" fill="{TEXT}">{"".join(uses)}</g>
<g id="xhot"><path transform="translate({n(peak_x)} {n(peak_y + 1)})scale({XHOT})" d="{limbs}" fill="none" stroke="{TEXT}" stroke-width="2.2" stroke-linejoin="round"/>
<g transform="{head}">{fire}<g class="ok" opacity="0" fill="#fff"><g transform="translate(0 640)"><g class="blink"><g transform="translate(0 -640)">{recolor(shape("O"))}{recolor(shape("CHECK"))}</g></g></g></g><g class="smile">{recolor(shape("O_SMILE"))}{recolor(shape("CHECK_SMILE"))}</g></g></g>
<g id="falling" fill="{TEXT}">{"".join(black)}</g>
<g class="hand" opacity="0"><path d="M0 0V31L7.5 24.2 12.6 35.8 18.2 33.4 13.2 22H23.5Z" fill="{TEXT}" stroke="#fff" stroke-width="2.5" stroke-linejoin="round"/></g>
</g></svg>
"""
    out = OUT / word["file"]
    out.write_text(svg)
    print(f"{out}  {len(svg.encode()) / 1000:.0f} KB")


if __name__ == "__main__":
    for word in WORDS.values():
        build(word)
