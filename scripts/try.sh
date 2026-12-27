#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if ! fcitx5-remote --check >/dev/null || [ "$(fcitx5-remote -m inkflow)" != 'inkflow' ]; then
  echo '未找到已加载的 InkFlow。请先安装、注销并重新登录，确认 Fcitx5 已启动。' >&2
  exit 1
fi
export GTK_IM_MODULE=fcitx
exec /usr/bin/python3 -B ./app/trial.py
