"""User-initiated theme design. No access to spelling, dictionary state, or draft contents."""

from urllib.parse import urlsplit
import http.client, json
import library as lib


def prompt(description):
    # Always send a bundled reference and SDK, never a user's modified files.
    if not description.strip():
        raise ValueError("请先描述想要的主题")
    if len(description) > 3000:
        raise ValueError("设计描述请控制在 3000 字内")
    sdk = (lib.HERE / "sdk/sdk.tsx").read_text()
    graphics = (lib.HERE / "sdk/graphics.ts").read_text()
    example = (lib.HERE / "sdk/example.tsx.txt").read_text()
    return (
        """你是 InkFlow 的界面设计师。请创作一个独立的 PsychoScript TSX 主题，兼顾可读性和创意。只输出有效 JSON 对象，字段为 manifest（对象）和 tsx（完整字符串，转义换行及引号），没有 Markdown。
manifest 示例 {"api":2,"name":"初雪","height":54,"fontSize":18,"weight":500,"maxChars":6,"center":false,"fps":0,"fontFamily":"Noto Sans CJK SC","tracking":0}。除非用户明确指定其他形状，日常主题采用单行横排，高度 46–56 像素，命中区位置固定，编号清晰，拼音由正文显示。可设置 maxTextWidth 为 170。允许高度 32–384，字号 12–27，字重 300–800，间距 -1 至 4，maxChars 2–12，fps 0–24。可用 Noto Serif CJK SC。画布不超过 1152×384，必须适配 1 至 9 个不等宽的候选。无需预设布局，可用任意路径、分层绘制和 s.seconds 动画。仅允许从 "../../sdk/sdk" 导入下面提供的函数。始终返回单一 box、一个 imeFrame、可选 art 和每个候选唯一的 tile。注意 label 坐标与 outline 坐标相对 tile 左上角。保证候选文字和点击区域不重叠或越界。候选文字由宿主绘制，不可自行构造数据。禁用浏览器、外部模块、文件、网络、eval 或无限循环。
SDK 源码
"""
        + sdk
        + "\n图形定义\n"
        + graphics
        + "\n可运行的最小示例\n"
        + example
        + "\n用户设计需求\n"
        + description.strip()
    )


def parse(raw):
    if len(raw) > 550000:
        raise ValueError("返回内容太长")
    raw = raw.strip()
    if raw.startswith(chr(96) * 3) and raw.endswith(chr(96) * 3):
        raw = raw[3:-3].strip()
        if raw[:4].lower() == "json":
            raw = raw[4:].strip()
    try:
        value = json.loads(raw)
        m = value["manifest"]
        code = value["tsx"]
        if not isinstance(m, dict) or not isinstance(code, str) or not code.strip():
            raise ValueError()
    except (TypeError, ValueError, KeyError) as ex:
        raise ValueError(
            "需要包含 manifest 对象和 tsx 字符串的 JSON，请检查模型输出"
        ) from ex
    if len(code.encode()) > 65536 or len(lib.dump(m).encode()) > 4096:
        raise ValueError("源码或配置文件过大")
    if not isinstance(m.get("name"), str) or not m["name"].strip():
        raise ValueError("缺少主题名称")
    modules = value.get("modules", {})
    if (
        not isinstance(modules, dict)
        or "index.tsx" in modules
        or "manifest.json" in modules
    ):
        raise ValueError("无效模块")
    files = {"index.tsx": code, "manifest.json": lib.dump(m), **modules}
    if (
        not lib.valid(files)
        or sum(len(v.encode()) for v in files.values()) > 200704
        or any(len(v.encode()) > 65536 for v in modules.values())
    ):
        raise ValueError("主题包模块名称或大小不合规")
    return files


def serialize(files):
    return lib.dump(
        dict(
            manifest=lib.conf(files),
            tsx=files["index.tsx"],
            modules={
                k: v
                for k, v in files.items()
                if k not in ["index.tsx", "manifest.json"]
            },
        )
    )


def request(endpoint, model, key, description):
    url = urlsplit(endpoint.strip())
    local = url.hostname in ("localhost", "127.0.0.1", "::1")
    if (
        not url.hostname
        or url.username
        or url.password
        or url.fragment
        or url.query
        or (url.scheme != "https" and not (url.scheme == "http" and local))
    ):
        raise ValueError("请使用完整 HTTPS 接口地址，本机服务可以用 HTTP")
    if not model.strip() or not url.path.endswith("/chat/completions"):
        raise ValueError("需填模型名和以 /chat/completions 结尾的完整地址")
    if not local and not key.strip():
        raise ValueError("远程接口请填写 API Key")
    body = json.dumps(
        dict(
            model=model.strip(),
            messages=[dict(role="user", content=prompt(description))],
            stream=False,
        ),
        ensure_ascii=False,
    ).encode()
    headers = {"Content-Type": "application/json"}
    if key.strip():
        headers["Authorization"] = "Bearer " + key.strip()
    connection = (
        http.client.HTTPSConnection
        if url.scheme == "https"
        else http.client.HTTPConnection
    )
    con = connection(url.hostname, url.port, timeout=60)
    try:
        con.request("POST", url.path, body=body, headers=headers)
        response = con.getresponse()
        if response.status != 200:
            raise ValueError(f"服务返回 HTTP {response.status}，请检查地址、模型和授权")
        data = response.read(524289)
        if len(data) > 524288:
            raise ValueError("模型响应过长")
        raw = json.loads(data)["choices"][0]["message"]["content"]
        if not isinstance(raw, str):
            raise TypeError()
        return raw
    except (KeyError, IndexError, TypeError, json.JSONDecodeError) as ex:
        raise ValueError("服务响应不符合 Chat Completions 格式") from ex
    except (OSError, http.client.HTTPException) as ex:
        raise ValueError("无法连接模型服务，请检查网络和服务配置") from ex
    finally:
        con.close()


def check_design(files):
    """Use the existing Rune validator without starting a preview window."""
    import subprocess
    import tempfile
    from pathlib import Path

    root = lib.HERE if (lib.HERE / "lib/inkflow-panel").is_file() else lib.BASE
    if not lib.valid(files):
        raise ValueError("主题文件格式错误")
    with tempfile.TemporaryDirectory(dir=root / "themes", prefix="check-") as path:
        folder = Path(path)
        for name, data in files.items():
            (folder / name).write_text(data, encoding="utf-8")
        result = subprocess.run(
            [root / "lib/inkflow-panel", "--check", folder.name],
            cwd=root,
            capture_output=True,
            text=True,
            timeout=10,
        )
        if result.returncode:
            raise ValueError(result.stderr.strip()[:240] or "主题校验失败")


def panel(w, parent):
    from visual import (
        Gtk,
        label,
        box,
        col,
        btn,
        wide,
        scroll,
        field,
        buffer_text,
        background,
    )

    description = Gtk.TextView(wrap_mode=Gtk.WrapMode.WORD_CHAR)
    entry = scroll(description)
    entry.set_min_content_height(100)
    endpoint = field("接口地址")
    model = field("模型名称")
    key = Gtk.PasswordEntry(show_peek_icon=True, placeholder_text="API Key")
    status = label("", "bad", wrap=True)

    def copy():
        try:
            parent.get_clipboard().set(prompt(buffer_text(description.get_buffer())))
            status.set_text("")
        except ValueError as exc:
            status.set_text(str(exc))

    def review(raw=""):
        win = Gtk.Window(
            title="导入设计", modal=True, transient_for=parent, destroy_with_parent=True
        )
        win.set_default_size(590, 460)
        area = Gtk.TextView(wrap_mode=Gtk.WrapMode.CHAR, monospace=True)
        area.get_buffer().set_text(raw)
        error = label("", "bad", wrap=True)
        checked = None
        serial = 0

        def invalidate(*_):
            nonlocal serial, checked
            serial += 1
            checked = None
            error.set_text("")
            apply.set_sensitive(False)

        def validate():
            invalidate()
            ticket = serial
            try:
                files = parse(buffer_text(area.get_buffer()))
            except ValueError as exc:
                error.set_text(str(exc))
                return

            def ready(_, err):
                nonlocal checked
                if not win.get_visible() or ticket != serial:
                    return
                if err:
                    error.set_text(err)
                    return
                checked = files
                apply.set_sensitive(True)

            background(lambda: check_design(files), ready)

        def save():
            if not checked:
                return
            try:
                lib.save("nocturne", checked, clone=True)
            except (OSError, ValueError) as exc:
                error.set_text(str(exc))
                return
            win.destroy()
            parent.destroy()
            w.show(3)

        apply = btn("应用", save, "primary")
        apply.set_sensitive(False)
        area.get_buffer().connect("changed", invalidate)
        win.set_child(
            col(
                label("主题 JSON"),
                scroll(area),
                error,
                box(wide(box()), btn("校验", validate), apply),
                cls="block",
            )
        )
        win.present()

    def fetch():
        args = (
            endpoint.get_text(),
            model.get_text(),
            key.get_text(),
            buffer_text(description.get_buffer()),
        )
        key.set_text("")
        send.set_sensitive(False)

        def done(result, err):
            if not parent.get_visible():
                return
            send.set_sensitive(True)
            status.set_text(err or "")
            if not err:
                review(result)

        background(lambda: request(*args), done)

    send = btn("发送设计要求与 SDK", fetch, "primary")
    return col(
        label("设计要求", "h"),
        entry,
        box(wide(btn("复制提示词", copy)), wide(btn("导入设计", review))),
        label("模型", "h"),
        endpoint,
        model,
        key,
        status,
        send,
        cls="block",
        gap=12,
    )
