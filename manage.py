#!/usr/bin/python3
import os, re, sys, shutil, subprocess, platform, time, tempfile
from pathlib import Path
import library
from gi.repository import Gio
from contextlib import contextmanager

os.umask(0o077)
root = Path(__file__).resolve().parent
data = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
config = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
profile = config / "fcitx5/profile"
uuid = "inkflow@local.prototype"
ext = data / "gnome-shell/extensions" / uuid
base = data / "inkflow"
addon = data / "fcitx5/addon/inkflow.conf"
im = data / "fcitx5/inputmethod/inkflow.conf"
install = sys.argv[1] == "install"
ident = library.IDENT
desktop = data / "applications/io.github.inkflow.Studio.desktop"
marker = "# " + ident + "\n"


def require(c, reason):
    if not c:
        raise SystemExit(reason)


def atomic(path, b):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        f.write(b.encode())
    os.replace(f.name, path)


def profile_text(src):
    groups = list(re.finditer(r"(?m)^\[Groups/(\d+)\]\s*$", src))
    require(groups, "没有找到 Fcitx5 的分组。请先完成 Fcitx5 拼音配置。")
    sections = re.split(r"(?m)(?=^\[)", src)
    removed = set()
    out = []
    counters = {}
    for sec in sections:
        m = re.match(r"\[Groups/(\d+)/Items/(\d+)\]", sec)
        if m and re.search(r'(?m)^Name="?inkflow"?\s*$', sec):
            removed.add(m[1])
            continue
        if m and m[1] in removed:
            sec = sec.replace(m[0], f"[Groups/{m[1]}/Items/{counters.get(m[1], 0)}]", 1)
        if m:
            counters[m[1]] = counters.get(m[1], 0) + 1
        out.append(sec)
    if install:
        if removed:
            return src
        for m in groups:
            num = m[1]
            out.insert(
                -1 if out[-1].startswith("[GroupOrder]") else len(out),
                f"\n[Groups/{num}/Items/{counters.get(num, 0)}]\nName=inkflow\nLayout=\n\n",
            )
    else:
        for i, sec in enumerate(out):
            m = re.match(r"\[Groups/(\d+)\]", sec)
            if not m:
                continue
            names = [
                n[1].strip('"')
                for x in out
                if x.startswith("[Groups/" + m[1] + "/Items/")
                if (n := re.search(r"(?m)^Name=(.+)$", x))
            ]
            fallback = (
                "pinyin"
                if "pinyin" in names
                else next(
                    (n for n in names if not n.startswith("keyboard-")),
                    names[0] if names else "",
                )
            )
            out[i] = re.sub(
                r'(?m)^DefaultIM="?inkflow"?$', lambda _: "DefaultIM=" + fallback, sec
            )
    return "".join(out)


def alive():
    return (
        subprocess.call(
            ["fcitx5-remote", "--check"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        == 0
    )


@contextmanager
def stopped():
    running = alive()
    if running:
        print("正在临时重启当前用户的 Fcitx5…", flush=True)
        subprocess.run(["fcitx5-remote", "-e"], check=True)
        for i in range(60):
            if not alive():
                break
            time.sleep(0.08)
        time.sleep(0.35)
        require(not alive(), "Fcitx5 仍在运行。请从托盘退出后重试。")
    try:
        yield
    finally:
        if running:
            subprocess.Popen(
                ["fcitx5", "-d"],
                cwd="/",
                start_new_session=True,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            for i in range(50):
                if alive():
                    break
                time.sleep(0.1)
            if not alive():
                print("Fcitx5 未自动启动。请重新登录。")


@contextmanager
def install_transaction(settings):
    if not install:
        yield
        return
    before = profile.read_text()
    previous = {
        k: settings.get_strv(k) for k in ("enabled-extensions", "disabled-extensions")
    }
    try:
        yield
    except BaseException:
        print("安装未完成，正在恢复用户设置。", file=sys.stderr)
        if profile.read_text() != before:
            atomic(profile, before)
        for k, v in previous.items():
            if list(settings.get_strv(k)) != list(v):
                settings.set_strv(k, v)
        Gio.Settings.sync()
        for p in (addon, im, desktop):
            if p.is_file() and p.read_text().startswith(marker):
                p.unlink()
        for p in (base, ext):
            if (
                not p.is_symlink()
                and (p / ".managed").is_file()
                and (p / ".managed").read_text() == ident
            ):
                shutil.rmtree(p)
        raise


def main():
    require(os.getuid() != 0, "请用普通用户运行，不要使用 sudo。")
    require(
        data.is_absolute()
        and config.is_absolute()
        and not re.search(r'[\n\r\\"]', str(data)),
        "不支持的用户目录格式。",
    )
    require(
        shutil.which("fcitx5") and shutil.which("fcitx5-remote"), "请先安装 Fcitx5。"
    )
    require(
        profile.is_file() and not profile.is_symlink(),
        "请先在 Fcitx5 配置中添加常用输入法，并使用普通的 profile 文件。",
    )
    require(
        platform.machine() == "x86_64" and platform.system() == "Linux",
        "仅支持 Linux x86_64。",
    )
    settings = Gio.Settings.new("org.gnome.shell")
    if install:
        for p in [base, ext, addon, im, desktop]:
            require(
                not p.exists() and not p.is_symlink(), f"{p} 已存在，请先卸载旧版本。"
            )
        require(
            re.search(
                r"\b50\.",
                subprocess.check_output(["gnome-shell", "--version"], text=True),
            ),
            "本包仅支持 GNOME Shell 50。",
        )
        version = subprocess.check_output(
            ["fcitx5", "--version"], text=True, stderr=subprocess.STDOUT
        )
        found = re.search(r"(\d+)\.(\d+)\.(\d+)", version)
        require(
            found and tuple(map(int, found.groups())) >= (5, 1, 19),
            "需要 Fcitx5 5.1.19 或更新版本。",
        )
        for f in (root / "lib").iterdir():
            ld = subprocess.run(
                ["ldd", str(f)],
                capture_output=True,
                text=True,
                env=dict(os.environ, LC_ALL="C"),
            )
            require(
                ld.returncode == 0 and "not found" not in ld.stdout + ld.stderr,
                "缺少依赖 " + str(f) + "\n" + ld.stdout + ld.stderr,
            )
        require(
            shutil.disk_usage(Path.home()).free > 300 * 1024**2,
            "请至少留出 300 MiB 可用空间。",
        )
    else:
        require(
            base.exists() or ext.exists() or im.exists() or addon.exists(),
            "当前用户没有安装此原型。",
        )
        for p in [base, ext]:
            if p.exists():
                require(
                    not p.is_symlink() and (p / ".managed").read_text() == ident,
                    "无法确认归属，已停止。",
                )
        for p in [addon, im, desktop]:
            if p.exists():
                require(
                    not p.is_symlink() and p.read_text().startswith(marker),
                    "配置文件归属不明确，已停止。",
                )
    profile_text(profile.read_text())
    with stopped(), install_transaction(settings):
        if not install and (base / "themes").is_dir():
            save = data / ("inkflow-themes-" + str(time.time_ns()))
            shutil.copytree(base / "themes", save, symlinks=True)
            print("主题备份", save)
        old = profile.read_text()
        new = profile_text(old)
        if old != new:
            backup = profile.with_name(
                "profile.before-inkflow-" + sys.argv[1] + "-" + str(time.time_ns())
            )
            atomic(backup, old)
            print("配置备份", backup)
        if install:
            base.mkdir(parents=True)
            atomic(base / ".managed", ident)
            for name in ("resources", "lib", "licenses", "themes", "sdk", "docs"):
                shutil.copytree(root / name, base / name)
            for name in ("state", "cache"):
                (base / name).mkdir()
            atomic(base / "active", "jade")
            for f in [
                "start.sh",
                "studio.py",
                "composer.py",
                "scenes.py",
                "lake.svg",
                "gallery.py",
                "designer.py",
                "visual.py",
                "preview.py",
                "library.py",
                "trial.py",
                "try.sh",
                "inkflow.svg",
                "README.md",
                "manage.py",
                "uninstall.sh",
                "tsconfig.json",
                "theme.py",
                "theme.sh",
            ]:
                shutil.copy2(root / f, base / f)
            library.restore_install()
            escaped = (
                str(base)
                .replace("%", "%%")
                .replace("$", chr(92) * 2 + "$")
                .replace(chr(96), chr(92) * 2 + chr(96))
            )
            atomic(
                desktop,
                marker
                + f"""[Desktop Entry]
Type=Application
Name=InkFlow
GenericName=主题工作台
Comment=试打拼音、修改候选窗和设计 TSX 主题
Exec=/bin/bash "{escaped}/start.sh"
Icon={base}/inkflow.svg
Terminal=false
StartupNotify=true
Categories=Utility;
Keywords=InkFlow;Pinyin;水杉;拼音;输入法;
""",
            )
            ext.mkdir(parents=True)
            atomic(ext / ".managed", ident)
            shutil.copytree(root / "extension", ext, dirs_exist_ok=True)
            atomic(
                addon,
                marker
                + f"""[Addon]
Name=InkFlow
Category=InputMethod
Version=0.4.0
Library={base}/lib/libinkflow
Type=SharedLibrary
OnDemand=True
Configurable=False

[Addon/Dependencies]
0=core:5.1.19
1=dbus
""",
            )
            atomic(
                im,
                marker
                + """[InputMethod]
Name=InkFlow
Name[zh_CN]=InkFlow
Icon=fcitx-pinyin
Label=IF
LangCode=zh_CN
Addon=inkflow
Configurable=False
""",
            )
        if old != new:
            atomic(profile, new)
        for key in ["enabled-extensions", "disabled-extensions"]:
            values = [s for s in settings.get_strv(key) if s != uuid]
            if key == "enabled-extensions" and install:
                values.append(uuid)
            if values != list(settings.get_strv(key)) and not settings.set_strv(
                key, values
            ):
                print("请在“扩展”应用中手动调整 InkFlow。")
        Gio.Settings.sync()
        if not install:
            for f in [addon, im, desktop]:
                f.unlink(missing_ok=True)
            for p in [ext, base]:
                if p.exists():
                    shutil.rmtree(p)
        else:
            if settings.get_boolean("disable-user-extensions"):
                print("请在 GNOME 扩展管理器里开启用户扩展。")
    print(
        "安装完成。请注销并登录，再从 Fcitx5 切换至“InkFlow”。"
        if install
        else "卸载完成。重新登录可清除 Shell 中已加载的扩展。"
    )


main()
