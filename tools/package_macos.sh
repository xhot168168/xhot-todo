#!/bin/zsh
# 打 macOS 安装包，Apple 芯片和 Intel 各一个，放到 target/dist。
#   tools/package_macos.sh                  两个都打
#   tools/package_macos.sh aarch64          只打 Apple 芯片
#   tools/package_macos.sh x86_64           只打 Intel
# 需要先装好两个编译目标：
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
set -euo pipefail
cd "${0:A:h}/.."

# GPUI 的着色器要求 macOS 12。
export MACOSX_DEPLOYMENT_TARGET=12.0
# 编译好的着色器里会记下编译目录，放在用户目录外，免得带上用户名。
export CARGO_TARGET_DIR=/tmp/xhot-todo-package
MAX_BYTES=10000000
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
dist=target/dist
mkdir -p $dist

(($#)) || set -- aarch64 x86_64
for arch in "$@"; do
    case $arch in
        aarch64) label=apple-silicon ;;
        x86_64) label=intel ;;
        *) echo "不认识的架构：$arch" >&2; exit 2 ;;
    esac
    triple=$arch-apple-darwin
    cargo build --release --locked --target $triple \
        --config "target.$triple.rustflags=['--remap-path-prefix=$HOME=~', '--remap-path-prefix=$PWD=xhot-todo']"
    # 报错信息里会带源码路径，别把打包的人的用户名发出去。
    if grep -qaF "$HOME/" $CARGO_TARGET_DIR/$triple/release/xhot-todo; then
        echo "程序里还有本机路径" >&2
        exit 1
    fi

    stage=$(mktemp -d)
    app="$stage/XHot Todo.app"
    mkdir -p $app/Contents/{MacOS,Resources}
    cp $CARGO_TARGET_DIR/$triple/release/xhot-todo $app/Contents/MacOS/
    cp assets/brand/xhot-todo.icns LICENSE $app/Contents/Resources/
    python3 tools/third_party_licenses.py $triple > $app/Contents/Resources/THIRD-PARTY-LICENSES.txt
    sed -e "s/@VERSION@/$version/" -e "s/@MIN_SYSTEM@/$MACOSX_DEPLOYMENT_TARGET/" \
        packaging/macos/Info.plist > $app/Contents/Info.plist
    plutil -lint -s $app/Contents/Info.plist
    # 临时签名：没有开发者身份，但 Apple 芯片要求程序必须有签名才能运行。
    codesign --force --sign - $app
    codesign --verify --strict $app

    ln -s /Applications $stage/Applications
    dmg=$dist/xhot-todo-$version-macos-$label.dmg
    hdiutil create -quiet -ov -fs HFS+ -format ULMO -volname 'XHot Todo' -srcfolder $stage $dmg
    rm -rf $stage

    bytes=$(stat -f %z $dmg)
    printf '%s  %.1f MB\n' $dmg $((bytes / 1e6))
    if ((bytes > MAX_BYTES)); then
        echo "超过 10 MB" >&2
        exit 1
    fi
done
