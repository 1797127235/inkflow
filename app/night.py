"""Persist candidate bar styles."""

import json

import library as lib

STYLES = {"ink": "墨黑", "line": "细线", "white": "白瓷"}
CHOICE = lib.HOME / "night.json"


def active_files():
    key = lib.current()
    try:
        return (
            lib.original(key)
            if key in lib.items()
            else lib.read_theme(lib.BASE / "themes" / key)
        )
    except (OSError, ValueError):
        return lib.original("nocturne")


def variant(mode, size, numbers):
    files = lib.original("nocturne")
    manifest = lib.conf(files)
    manifest.update(
        name=STYLES[mode],
        fontSize=size,
        height=max(50, size + 32),
        nightStyle=mode,
        showNumbers=numbers,
    )
    files["manifest.json"] = lib.dump(manifest)
    files["index.tsx"] = (
        files["index.tsx"]
        .replace('mode:string="ink"', "mode:string=" + json.dumps(mode))
        .replace("numbers=true", "numbers=" + json.dumps(numbers))
    )
    return files


def select_variant(mode, size, numbers):
    if (mode, size, numbers) == ("ink", 17, True):
        if lib.installed():
            lib.theme.select("nocturne")
        lib.put(lib.HOME / "selection.json", lib.dump("nocturne"))
        return
    files = variant(mode, size, numbers)
    # Only update the generated copy. Never modify an imported theme or a draft.
    key = lib.load(CHOICE)
    if (
        not lib.custom(key)
        or key not in lib.items()
        or not lib.conf(lib.original(key)).get("nightStyle")
    ):
        key = lib.save("nocturne", files, clone=True)
        lib.put(CHOICE, lib.dump(key))
    else:
        lib.save(key, files)
