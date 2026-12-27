"""End-to-end stdio test. Only use a disposable profile and the staged binaries."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def run(directory):
    with tempfile.TemporaryDirectory() as tmp:
        profile = Path(tmp) / "InkFlow"
        home = profile / "studio"

        def start(name, *args, **kw):
            return subprocess.Popen([directory / f"InkFlow-{name}.exe", *args], cwd=directory,
                                    env=dict(os.environ, LOCALAPPDATA=tmp), **kw)

        with start("Settings", "--initialize") as settings:
            assert settings.wait(timeout=20) == 0
        assert (home / "keys.conf").is_file()
        assert not (home / "ai.json").exists()
        proc = start("MCP", stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        host = None
        counter = 0

        def rpc(method, params, notify=False):
            nonlocal counter
            counter += 1
            msg = dict(jsonrpc="2.0", method=method, params=params)
            if not notify:
                msg["id"] = counter
            proc.stdin.write((json.dumps(msg) + "\n").encode())
            proc.stdin.flush()
            if not notify:
                reply = json.loads(proc.stdout.readline())
                assert reply.get("id") == counter and "result" in reply, reply
                return reply["result"]

        def call(name, deny=False, **arguments):
            reply = rpc("tools/call", dict(name=name, arguments=arguments))
            assert bool(reply.get("isError")) == deny, (name, str(reply)[:500])
            return reply.get("structuredContent")

        def grants(**values):
            (home / "ai.json").write_text(json.dumps(dict(enabled=True, **values)), encoding="utf-8")

        try:
            rpc("initialize", dict(protocolVersion="2025-06-18", capabilities={},
                                   clientInfo=dict(name="inkflow-test", version="1")))
            rpc("notifications/initialized", {}, True)
            tools = {t["name"] for t in rpc("tools/list", {})["tools"]}
            assert "config_apply" in tools and "theme_apply" in tools and len(tools) >= 11
            call("config_describe", deny=True)
            grants(settings=True)
            assert call("config_describe")["settings"]["count"]["value"] == 5
            assert call("config_describe")["settings"]["sound_enabled"]["value"] is False
            call("config_apply", deny=True, settings={"sound_volume": 101})
            call("config_apply", deny=True, settings={"learning": True})
            call("theme_list", deny=True)
            grants(settings=True, themes=True, shortcuts=True, applications=True,
                   phrases=True, scenes=True, diagnostics=True, packs=True)
            initial = call("config_describe")
            assert initial["phrases"] == initial["packs"] == {}
            assert "source" not in initial["schema"]["packs"]
            patch = dict(settings={"count": 7, "sound_pack": "wood", "sound_volume": 36,
                                   "sound_select": False}, shortcuts={"switch": "Control+F8"},
                         applications={"inkflow-smoke": "en"},
                         scenes={"办公": {"apps": ["inkflow-smoke"], "language": "zh", "theme": "moonrise"}},
                         phrases={"weeknote": "本周总结"},
                         packs={"项目": {"entries": [["xiangmuzhoubao", "项目周报"]], "enabled": False}})
            assert not call("config_apply", preview=True, **patch)["applied"]
            assert not (profile / "work/input.conf").exists()
            host = start("Host")
            for _ in range(100):
                status = call("diagnostics_read")
                if status["host"] and status["ready"]:
                    break
                time.sleep(.1)
            assert host.poll() is None and status["host"] and status["ready"], status
            assert call("config_apply", **patch)["applied"]
            assert call("config_export")["settings"]["count"] == 7
            assert call("config_export")["packs"] == patch["packs"]
            published = (profile / "work/input.conf").read_text(encoding="utf-8").splitlines()
            assert {"sound_pack=wood", "sound_volume=36", "sound_select=0"} <= set(published)
            with start("Smoke", "--preferences") as smoke:
                assert smoke.wait(timeout=20) == 0
            call("undo_last")
            assert call("config_export")["settings"]["count"] == 5
            assert call("config_export")["settings"]["sound_pack"] == "paw"
            call("config_apply", deny=True, settings={"ui_language": "en"})
            assert call("config_apply", settings={"output_script": "traditional"})["applied"]
            with start("Smoke", "--traditional") as smoke:
                assert smoke.wait(timeout=20) == 0
            call("undo_last")
            assert call("config_export")["settings"]["output_script"] == "simplified"
            assert len(call("theme_list")["themes"]) == 18
            assert "sdk.tsx" in call("theme_sdk")
            whale = call("theme_read", theme_id="whale")
            assert set(whale["assets"]) == set(whale["manifest"]["assets"])
            assert whale["assets"]["watch-0.png"].startswith("iVBORw0KGgo")
            call("theme_apply", deny=True, **dict(whale, assets={}))
            assert call("theme_apply", validate_only=True, **whale)["valid"]
            assert call("theme_apply", **whale)["applied"]
            assert call("theme_read") == whale
            call("undo_last")
            theme = call("theme_read", theme_id="glass")
            call("theme_apply", deny=True, manifest=theme["manifest"], tsx="export ???")
            assert call("theme_apply", validate_only=True, **theme)["valid"]
            assert call("theme_apply", **theme)["applied"]
            assert call("theme_list")["active"].startswith("studio-")
            call("undo_last")
            assert call("theme_style", style="white", size=19)["applied"]
            call("theme_select", theme_id="moonrise")
            assert (profile / "active").read_text() == "moonrise"
            grants(settings=True)
            call("theme_read", deny=True)
            call("undo_last", deny=True)
            (home / "ai.json").write_text("{}")
            call("config_export", deny=True)
            print("Windows MCP permissions, live preferences, themes and undo OK")
        finally:
            if host and host.poll() is None:
                host.kill()
                host.wait()
            proc.stdin.close()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()


if __name__ == "__main__":
    run(Path(sys.argv[1]).resolve())
