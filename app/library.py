"""Storage for the InkFlow workbench. No writes into the extracted distribution."""

import ctypes, json, os, re, shutil, tempfile, time, uuid
from pathlib import Path
import theme
import lexicon

HERE = Path(__file__).resolve().parents[1]
ASSETS = HERE / "app/assets"
BASE = theme.root
HOME = BASE.parent / "inkflow-studio"
CACHE = (
    Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "inkflow-studio"
)
IDENT = "InkFlow 0.12"
DAILY = theme.stock
EXTRAS = theme.extras
STOCK = DAILY + EXTRAS
SCHEMES = ["quanpin", "xiaohe", "ziranma", "microsoft", "shoudao", "smart_abc"]
RENDERERS = ["native", "cpu", "gpu"]
DEFAULTS = dict(
    renderer="cpu",
    scheme="quanpin",
    count="5",
    chinese="1",
    fuzzy="0",
    nasal="0",
    nl="0",
    correct="1",
    transpose="1",
    neighbor="1",
    suffix="1",
    inline="1",
    english_rows="1",
    paired="1",
    corner="0",
    hollow="0",
    paths="1",
    symbols="0",
    mixed="1",
    versions="1",
    numbers="1",
    smart="1",
    remember="1",
    english="0",
    neural="1",
    surrounding="0",
    predict="0",
    learning="0",
    learn_after="2",
    clock_phrases="1",
    learn_shortcuts="0",
    split="1",
    personal="1",
    context="0",
)
HEX = re.compile(r"#[a-fA-F0-9]{6}(?![0-9a-fA-F])")


def installed_version():
    try:
        return (BASE / ".managed").read_text()
    except (OSError, UnicodeError):
        return None


def installed():
    return installed_version() == IDENT


def install_label():
    if installed():
        return "系统试打"
    return (
        "升级至 0.12"
        if installed_version() in ("InkFlow 0.10", "InkFlow 0.11")
        else "安装输入法"
    )


def put(path, text):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(
        dir=path.parent, mode="w", encoding="utf-8", delete=False
    ) as f:
        f.write(text)
    os.replace(f.name, path)


def dump(v):
    return json.dumps(v, ensure_ascii=False, indent=2) + "\n"


def load(path, default=None):
    try:
        if not path.is_symlink() and path.stat().st_size < 1200000:
            return json.loads(path.read_text())
    except (OSError, ValueError):
        pass
    return default


def settings():
    values = load(HOME / "settings.json", {})
    return valid_settings(values)


def valid_settings(values):
    result = DEFAULTS.copy()
    if isinstance(values, dict):
        for k in result:
            if values.get(k) in (
                RENDERERS
                if k == "renderer"
                else SCHEMES
                if k == "scheme"
                else ["1", "2", "3", "5", "10"]
                if k == "learn_after"
                else list("3456789")
                if k == "count"
                else list("123")
                if k == "english_rows"
                else ["0", "1"]
            ):
                result[k] = values[k]
    return result


def default_keys():
    return dict(
        line.split("=", 1)
        for line in (HERE / "app/shortcuts.conf").read_text().splitlines()
        if line
    )


def keymap():
    keys = default_keys()
    saved = load(HOME / "keymap.json", {})
    if isinstance(saved, dict):
        for name, value in saved.items():
            if (
                name in keys
                and isinstance(value, str)
                and re.fullmatch(r"[A-Za-z0-9_+,]{0,96}", value)
            ):
                keys[name] = value
        # New actions must never displace existing custom bindings during an upgrade.
        assigned = {
            key.lower()
            for name in saved
            if name in keys
            for key in keys[name].split(",")
            if key
        }
        for name in keys.keys() - saved.keys():
            keys[name] = ",".join(
                key for key in keys[name].split(",") if key.lower() not in assigned
            )
    return keys


def save_keys(values):
    put(HOME / "keymap.json", dump(values))
    if installed():
        put(BASE / "keymap.conf", "".join(f"{k}={values[k]}\n" for k in default_keys()))


APP_ID = re.compile(r"[a-z0-9._-]{1,128}", re.ASCII)


POLICIES = (
    "default",
    "zh",
    "en",
    "remember",
    "native",
    "zh-native",
    "en-native",
    "remember-native",
)


def rules():
    data = load(HOME / "applications.json", {})
    if not isinstance(data, dict):
        return {}
    return {k: v for k, v in data.items() if APP_ID.fullmatch(k) and v in POLICIES}


def remembered():
    try:
        lines = (HOME / "modes.conf").read_text().splitlines()
    except (OSError, UnicodeError):
        return {}
    found = {}
    for item in lines:
        name, _, value = item.partition("=")
        if APP_ID.fullmatch(name) and value in ("zh", "en"):
            found[name] = value
    return found


def save_rules(data):
    put(HOME / "applications.json", dump(data))
    publish_applications(settings(), force=True)


def publish_applications(values, force=False):
    lines = [
        f"{k}={values[k]}"
        for k in (
            "smart",
            "remember",
            "english",
            "numbers",
            "paired",
            "paths",
            "renderer",
        )
    ]
    lines.append(
        "surrounding="
        + ("1" if values["neural"] == values["surrounding"] == "1" else "0")
    )
    lines.extend(f"rule.{name}={policy}" for name, policy in sorted(rules().items()))
    path = HOME / "applications.conf"
    text = "\n".join(lines) + "\n"
    if force or not path.exists() or path.read_text() != text:
        put(path, text)


def vocabulary(default=False):
    if not default:
        try:
            return lexicon.vocabulary((HOME / "vocabulary.txt").read_text())
        except (OSError, ValueError):
            pass
    return lexicon.vocabulary((HERE / "app/vocabulary.txt").read_text())


def save_settings(values):
    if values["personal"] == "0":
        values["learning"] = "0"
    if values["learning"] == "0":
        values["context"] = "0"
    put(HOME / "settings.json", dump(values))
    publish_applications(values)
    content = "".join(f"{k}={values[k]}\n" for k in DEFAULTS)
    content += "vocabulary=" + "|".join(vocabulary().splitlines()) + "\n"
    put(CACHE / "input.conf", content)
    if installed():
        put(BASE / "input.conf", content + f"generation={time.time_ns()}\n")


def read_theme(path):
    if path.is_symlink():
        raise ValueError("不读取软链接主题")
    return {
        p.name: p.read_text()
        for p in sorted(path.iterdir())
        if (
            p.name == "manifest.json"
            or re.fullmatch(r"[\w-]{1,48}\.tsx?", p.name, re.ASCII)
        )
        and not p.is_symlink()
        and p.is_file()
        and p.stat().st_size <= 65536
    }


def valid(f):
    return (
        isinstance(f, dict)
        and "index.tsx" in f
        and "manifest.json" in f
        and len(f) <= 25
        and all(
            (k == "manifest.json" or re.fullmatch(r"[\w-]{1,48}\.tsx?", k, re.ASCII))
            and isinstance(v, str)
            for k, v in f.items()
        )
    )


def conf(files):
    try:
        m = json.loads(files["manifest.json"])
        if isinstance(m, dict):
            return m
    except (ValueError, KeyError):
        pass
    return {}


def title(files):
    name = conf(files).get("name")
    return name.strip()[:28] if isinstance(name, str) and name.strip() else "未命名"


def custom(key):
    return isinstance(key, str) and bool(re.fullmatch("studio-[a-f0-9]{16}", key))


def items():
    keys = list(STOCK)
    for p in sorted(
        (HOME / "themes").glob("studio-*.json"),
        key=lambda p: p.stat().st_mtime_ns,
        reverse=True,
    ):
        if custom(p.stem) and valid(load(p)):
            keys.append(p.stem)
    return keys


def original(key):
    if key in STOCK:
        return read_theme(HERE / "themes" / key)
    if not custom(key):
        raise ValueError("主题编号无效")
    obj = load(HOME / "themes" / (key + ".json"))
    if not valid(obj):
        raise ValueError("主题文件已移走或无法读取")
    return obj


def current():
    try:
        if installed():
            return (BASE / "active").read_text().strip()
    except OSError:
        pass
    return load(HOME / "selection.json", "jade")


def draft(key):
    f = load(HOME / "drafts" / (key + ".json"))
    return f if valid(f) else original(key)


def store_draft(key, f):
    if not (key in STOCK or custom(key)) or not valid(f):
        raise ValueError("主题格式无效")
    put(HOME / "drafts" / (key + ".json"), dump(f))


def history(key):
    if not custom(key):
        return []
    return sorted((HOME / "history" / key).glob("*.json"), reverse=True)


def publish(key, files):
    # Switch multi-module bundles as a single directory, including removed modules.
    if not custom(key) or not valid(files):
        raise ValueError("主题内容无效")
    root = BASE / "themes"
    dest = root / key
    tmp = Path(tempfile.mkdtemp(dir=root, prefix=".studio-"))
    try:
        for name, source in files.items():
            put(tmp / name, source)
        if dest.is_symlink():
            raise ValueError("目录冲突，请另存副本")
        if dest.exists():
            known = load(HOME / "applied" / (key + ".json"))
            if read_theme(dest) != known or set(p.name for p in dest.iterdir()) != set(
                known
            ):
                raise ValueError("检测到外部编辑。请另存副本，以保留原文件。")
            exchange = ctypes.CDLL(None, use_errno=True).renameat2
            if exchange(-100, os.fsencode(tmp), -100, os.fsencode(dest), 2):
                raise OSError(ctypes.get_errno(), "无法原子切换主题")
        else:
            tmp.rename(dest)
        put(HOME / "applied" / (key + ".json"), dump(files))
    finally:
        if tmp.exists():
            shutil.rmtree(tmp)


def save(key, files, clone=False):
    if not valid(files):
        raise ValueError("主题文件不全")
    old = original(key)
    change = files != old
    new = clone or (key in STOCK and change)
    source = key
    if new:
        key = "studio-" + uuid.uuid4().hex[:16]
    if installed():
        if custom(key):
            publish(key, files)
        theme.select(key)
    if new or change:
        if not new:
            put(HOME / "history" / key / (str(time.time_ns()) + ".json"), dump(old))
        put(HOME / "themes" / (key + ".json"), dump(files))
        for path in history(key)[20:]:
            path.unlink()
    put(HOME / "selection.json", dump(key))
    if not clone or change:
        (HOME / "drafts" / (source + ".json")).unlink(missing_ok=True)
    return key


def restore_install():
    # Bring the user's last explicitly saved choice over, never their draft.
    save_settings(settings())
    save_keys(keymap())
    key = load(HOME / "selection.json")
    if key in items():
        if custom(key):
            publish(key, original(key))
        theme.select(key)


def create_design(files):
    """Keep fresh, unverified code separate from saved themes and other drafts."""
    if not valid(files):
        raise ValueError("设计文件不完整")
    key = "studio-" + uuid.uuid4().hex[:16]
    base = read_theme(HERE / "themes" / "minimal")
    info = conf(base)
    info["name"] = "草稿 · " + title(files)[:20]
    base["manifest.json"] = dump(info)
    put(HOME / "themes" / (key + ".json"), dump(base))
    store_draft(key, files)
    return key


def profile_data():
    """Settings only. Dictionary history and credentials do not belong here."""
    return {
        "format": "inkflow-settings-1",
        "settings": settings(),
        "shortcuts": keymap(),
        "applications": rules(),
    }


def read_profile(path):
    if not path.is_file() or path.stat().st_size > 512 * 1024:
        raise ValueError("请选择 512 KiB 以内的设置文件。")
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or data.get("format") != "inkflow-settings-1":
        raise ValueError("请使用由 InkFlow 导出的设置。")
    opts, keys, apps = (data.get(k) for k in ("settings", "shortcuts", "applications"))
    if (
        not isinstance(opts, dict)
        or valid_settings(opts) != opts
        or (
            opts["learning"] == "1"
            and opts["personal"] != "1"
            or opts["context"] == "1"
            and opts["learning"] != "1"
        )
    ):
        raise ValueError("输入选项不完整或有冲突。")
    if (
        not isinstance(keys, dict)
        or keys.keys() != default_keys().keys()
        or keys["pending"] not in ("raw", "finish", "cancel")
    ):
        raise ValueError("快捷键不完整。")
    taken = set()
    for name, value in keys.items():
        if not isinstance(value, str) or not re.fullmatch(
            r"[A-Za-z0-9_+,]{0,96}", value
        ):
            raise ValueError("快捷键格式不正确。")
        if value and name != "pending":
            for key in value.lower().split(","):
                if not key or key in taken:
                    raise ValueError("快捷键重复或为空。")
                taken.add(key)
    if not isinstance(apps, dict) or any(
        not APP_ID.fullmatch(k) or v not in POLICIES for k, v in apps.items()
    ):
        raise ValueError("应用规则格式不正确。")
    return data


def restore_profile(data):
    previous = profile_data()
    backup = HOME / "backups" / ("settings-" + str(time.time_ns()) + ".json")
    put(backup, dump(previous))

    def apply(value):
        put(HOME / "applications.json", dump(value["applications"]))
        save_settings(value["settings"].copy())
        save_keys(value["shortcuts"])

    try:
        apply(data)
    except OSError:
        apply(previous)
        raise
    return backup
