#!/usr/bin/env python3
"""列出编进程序的第三方代码和它们的许可证全文，随安装包分发。

    python3 tools/third_party_licenses.py aarch64-apple-darwin > 输出文件

出现没有确认过的许可证时报错，确认与 Apache-2.0 兼容后再加进 ALLOWED。
"""

import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ALLOWED = {
    "0BSD", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "BSL-1.0", "CC0-1.0", "ISC",
    "MIT", "MIT-0", "MPL-2.0", "Unicode-3.0", "Unlicense", "Zlib",
}
# 不是独立的包，而是改写进源码的部分
ADAPTED = """\
src/ui/sun_moon.rs
  From Uiverse.io by Type-Delta - https://uiverse.io/Type-Delta/happy-mule-45
  MIT License, Copyright (c) Type-Delta
"""


def accepted(expression: str) -> bool:
    """`OR` 里有一个可用即可，`AND` 必须都可用。"""
    expression = expression.replace("/", " OR ")
    expression = re.sub(r"\s+WITH\s+\S+", "", expression)
    words = re.findall(r"[()]|[^\s()]+", expression)
    python = {"OR": "or", "AND": "and", "(": "(", ")": ")"}
    return eval(" ".join(python.get(word, str(word in ALLOWED)) for word in words))


def linked(metadata: dict) -> list[dict]:
    """从本项目出发，只沿着真正编进程序的依赖走。"""
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    packages = {package["id"]: package for package in metadata["packages"]}
    root = metadata["resolve"]["root"]
    seen, todo = {root}, [root]
    while todo:
        for dep in nodes[todo.pop()]["deps"]:
            normal = any(kind["kind"] is None for kind in dep["dep_kinds"])
            macro = any("proc-macro" in t["kind"] for t in packages[dep["pkg"]]["targets"])
            if normal and not macro and dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                todo.append(dep["pkg"])
    return sorted((packages[id] for id in seen - {root}), key=lambda p: (p["name"], p["version"]))


def main():
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", sys.argv[1]]
    packages = linked(json.loads(subprocess.run(command, check=True, capture_output=True).stdout))
    refused = [p for p in packages if not accepted(p["license"] or "")]
    if refused:
        sys.exit("许可证未确认：" + "、".join(f"{p['name']} ({p['license']})" for p in refused))

    print("xhot-todo includes the following third-party software.\n")
    print(ADAPTED)
    texts = defaultdict(list)
    for package in packages:
        name = f"{package['name']} {package['version']}"
        print(f"{name}  [{package['license']}]  {package['repository'] or ''}".rstrip())
        folder = Path(package["manifest_path"]).parent
        for file in sorted(folder.iterdir()):
            if file.is_file() and re.match(r"(?i)(licen[sc]e|copying|notice|copyright|unlicense)", file.name):
                texts[file.read_text("utf-8", "replace").strip().replace("\r\n", "\n")].append(name)
    for text, names in sorted(texts.items(), key=lambda item: item[1]):
        print("\n" + "=" * 80)
        print(", ".join(dict.fromkeys(names)))
        print("=" * 80 + "\n")
        print(text)


main()
