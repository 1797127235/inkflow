#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if [ ! -f SHA256SUMS ]; then echo "请先执行 bash build.sh，再从 build/ 目录中解压 InkFlow 安装包并运行安装脚本。" >&2; exit 1; fi
sha256sum --check --quiet SHA256SUMS || { echo "安装包文件校验失败，请重新解压完整安装包。" >&2; exit 1; }
exec /usr/bin/python3 -B ./scripts/manage.py install
