"""Small per-user theme switcher. The UI worker remains the authoritative loader."""

from pathlib import Path
import json, os, re, sys, shutil, subprocess, tempfile

root = (
    Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share") / "inkflow"
)
stock = (
    "nocturne",
    "jade",
    "paper",
    "lilac",
    "blossom",
    "brass",
    "tide",
    "apricot",
    "bamboo",
    "terminal",
    "dusk",
)
extras = ("minimal", "glass", "cyber", "orbit", "fan")


def valid_id(name):
    return bool(re.fullmatch(r"[a-zA-Z0-9_-]{1,48}", name))


def entries():
    for folder in sorted((root / "themes").iterdir()):
        if valid_id(folder.name) and folder.is_dir() and not folder.is_symlink():
            yield folder.name


def title(name):
    try:
        return json.loads((root / "themes" / name / "manifest.json").read_text())[
            "name"
        ]
    except (OSError, ValueError, KeyError, TypeError):
        return name


def select(name):
    if name not in entries():
        raise ValueError("找不到本地主题")
    with tempfile.NamedTemporaryFile(dir=root, delete=False) as f:
        f.write(name.encode())
    os.replace(f.name, root / "active")


def status():
    try:
        return json.loads((root / "state/ui.json").read_text())
    except (OSError, ValueError):
        return {}


def check(names):
    try:
        subprocess.run(
            [str(root / "lib/inkflow-panel"), "--check", *names],
            check=True,
            cwd=root,
            timeout=30,
        )
    except (subprocess.SubprocessError, OSError):
        raise SystemExit("主题检查失败。请检查 manifest.json、TSX 语法和候选布局。")


def main():
    if not (root / ".managed").is_file():
        raise SystemExit("请先安装 InkFlow v0.12。")
    args = sys.argv[1:] or ["list"]
    if args == ["list"]:
        active = (root / "active").read_text().strip()
        for name in entries():
            print("*" if name == active else " ", name, title(name))
        print("主题目录", root / "themes")
        print("最近一次渲染状态", status())
    elif args[0] == "check":
        names = args[1:] or list(entries())
        if not all(n in entries() for n in names):
            raise SystemExit("未找到主题。")
        check(names)
    elif len(args) == 2 and args[0] == "new":
        name = args[1]
        if not valid_id(name) or (root / "themes" / name).exists():
            raise SystemExit(
                "请用新的目录名，仅限 1–48 个英文字母、数字、短横线或下划线。"
            )
        dest = root / "themes" / name
        dest.mkdir()
        src = root / "themes/minimal"
        shutil.copy2(src / "index.tsx", dest / "index.tsx")
        conf = json.loads((src / "manifest.json").read_text())
        conf["name"] = name
        (dest / "manifest.json").write_text(
            json.dumps(conf, ensure_ascii=False, indent=2)
        )
        print("编辑文件", dest / "index.tsx")
        print("使用主题请运行 bash theme.sh", name)
    elif len(args) == 1 and args[0] in entries():
        check(args)
        select(args[0])
        print("已选择", title(args[0]))
    else:
        raise SystemExit(
            "用法  bash theme.sh [list | 主题目录名 | new 新名称 | check [主题目录名]]"
        )


if __name__ == "__main__":
    main()
