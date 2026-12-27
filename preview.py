"""Serialize renders on a worker. Coalesce typing and ignore superseded frame IDs."""

import subprocess, threading, json, time, re
from gi.repository import GLib
import library as lib


class Preview:
    def __init__(self, deliver):
        self.deliver = deliver
        self.pending = None
        self.cv = threading.Condition()
        self.done = False
        self.procs = {}
        self.last = None
        self.lookup = None
        self.settings = None
        threading.Thread(target=self.run, daemon=True).start()

    def submit(self, *job):
        with self.cv:
            self.pending = job
            self.cv.notify()

    def remove(self, name):
        process = self.procs.pop(name, None)
        if process:
            if process.poll() is None:
                process.kill()
            process.wait()
            process.stdin.close()
            process.stdout.close()

    def call(self, name, s, args):
        proc = self.procs.get(name)
        if not proc:
            proc = self.procs[name] = subprocess.Popen(
                [str(lib.HERE / "lib" / name), *args],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
            )
        proc.stdin.write((s + "\n").encode())
        proc.stdin.flush()
        out = proc.stdout.readline()
        if not out:
            raise RuntimeError(name + " 已停止，请检查依赖、字体或显卡驱动")
        return out

    def render(self, files, raw, selected, options, page=1):
        if options != self.settings:
            self.remove("inkflow-lookup")
            self.lookup = None
            self.settings = options
        if self.lookup != (raw, page):
            if not re.fullmatch("[a-z';]{0,80}", raw):
                raise ValueError("试打区只接受拼音字母、分号和隔音符号")
            self.words = (
                self.call(
                    "inkflow-lookup",
                    raw + "\t" + str(page),
                    [str(lib.HERE), str(lib.CACHE)],
                )
                .decode()
                .rstrip("\r\n")
                .split("\t")
                if raw
                else []
            )
            self.words = [w for w in self.words if w]
            self.lookup = (raw, page)
        words = (
            self.words
            or ["你好", "世界", "春风", "明月", "山河"][: int(options["count"])]
        )
        req = dict(
            words=words,
            selected=selected % len(words),
            page=page,
            raw=raw,
            time=time.monotonic() % 3600,
        )
        if self.last != files:
            req["files"] = files
        info = json.loads(
            self.call("inkflow-panel", json.dumps(req, ensure_ascii=False), ["--studio"])
        )
        if "error" in info:
            self.last = None
            return info, None, self.words
        self.last = files
        size = info["width"] * info["height"] * 4
        if not 0 < size <= 1152 * 384 * 4:
            raise ValueError("画面尺寸超限")
        pixels = self.procs["inkflow-panel"].stdout.read(size)
        if len(pixels) != size:
            raise RuntimeError("画面传输中断")
        return info, pixels, self.words

    def run(self):
        while True:
            with self.cv:
                self.cv.wait_for(lambda: self.pending or self.done)
                if self.done:
                    break
                ticket, *job = self.pending
                self.pending = None
            watchdog = threading.Timer(8, self.kill)
            watchdog.daemon = True
            watchdog.start()
            try:
                answer = self.render(*job)
            except Exception as ex:
                self.last = self.lookup = None
                for name in list(self.procs):
                    self.remove(name)
                answer = ({"error": str(ex)}, None, [])
            finally:
                watchdog.cancel()
            if not self.done:
                GLib.idle_add(self.deliver, ticket, *answer)
        for name in list(self.procs):
            self.remove(name)

    def kill(self):
        for proc in list(self.procs.values()):
            if proc.poll() is None:
                proc.kill()

    def close(self):
        with self.cv:
            self.done = True
            self.cv.notify()
        self.kill()
