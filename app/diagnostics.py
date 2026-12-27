"""On-demand, local aggregate diagnostics. Never launch Fcitx or log input."""

import json
from pathlib import Path

from gi.repository import Gio, GLib


def _call(method, signature):
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    try:
        reply = bus.call_sync(
            "org.fcitx.Fcitx5",
            "/org/fcitx/Fcitx5/InkFlow",
            "org.inkflow.Diagnostics",
            method,
            None,
            GLib.VariantType.new(signature),
            Gio.DBusCallFlags.NO_AUTO_START,
            900,
            None,
        ).unpack()
        return reply[0] if reply else None
    except GLib.Error as exc:
        raise RuntimeError(
            "未连接到 InkFlow，请在 Fcitx5 中切换到 InkFlow 后刷新。"
        ) from exc


def _pss(pid):
    if not isinstance(pid, int) or pid <= 0:
        return "—"
    try:
        with Path(f"/proc/{pid}/smaps_rollup").open() as rows:
            for line in rows:
                if line.startswith("Pss:"):
                    return f"{int(line.split()[1]) / 1024:.1f} MiB"
    except (OSError, ValueError, IndexError):
        pass
    return "—"


def snapshot():
    data = json.loads(_call("Status", "(s)"))
    data["fcitx_memory"] = _pss(data["host"])
    data["panel_memory"] = _pss(data["panel"])
    return data


def reload_display():
    _call("ReloadDisplay", "()")


def restart():
    if not _call("RestartPanel", "(b)"):
        raise RuntimeError("正在恢复或 GNOME Shell 不可用，请稍后刷新。")
    return True


def state(data):
    if data.get("renderer") == "native":
        return "轻量 · Fcitx5 原生候选"
    if data["recovering"]:
        return "正在恢复 · 原生候选"
    if data["asleep"]:
        return "已休眠 · 输入时唤醒"
    if data["bound"] and data["ready"]:
        return (
            "标准 · Rune 静态" if data.get("renderer") == "cpu" else "高级 · Rune 动画"
        )
    if data["panel"] > 0 and not data["ready"]:
        return "正在启动 · 原生候选"
    return "原生候选 · 未连接扩展"


def timing(row):
    if not row["n"]:
        return "暂无样本"
    return f"{row['p50'] / 1000:.2f}  /  {row['p95'] / 1000:.2f}  /  {row['max'] / 1000:.2f}  ms"
