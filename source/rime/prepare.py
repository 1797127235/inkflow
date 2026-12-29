"""Build the six packaged Rime schemas, dictionaries and native worker."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SCHEMES = json.loads((HERE / "schemes.json").read_text("utf8"))
SCHEMAS = [item["schema"] for item in SCHEMES]
FULL = next(item["schema"] for item in SCHEMES if item.get("full"))


def mixed_terms(data):
    # Keep distinctive capitalization and multi-word names from Ice. Importing
    # the entire English dictionary would turn ordinary pinyin into English.
    terms = {}
    for line in (data / "en_dicts/en_ext.dict.yaml").read_text("utf8").splitlines():
        fields = line.split("\t")
        if len(fields) < 2:
            continue
        word, code = fields[:2]
        if (re.fullmatch("[A-Za-z]{5,24}", code) and re.fullmatch("[A-Za-z .]+", word)
                and (re.search("[a-z][A-Z]|[A-Z]{2}", word) or " " in word)
                and re.sub("[ .]", "", word).lower() == code.lower()):
            terms.setdefault(code.lower(), word)
    for word in (HERE / "terms.txt").read_text("utf8").splitlines():
        code = re.sub("[ .]", "", word)
        if not re.fullmatch("[A-Za-z]{3,24}", code):
            raise ValueError("Invalid mixed term: " + word)
        terms[code.lower()] = word
    # Load a flat lookup table once per worker, without scanning it on keypress.
    rows = (f'    ["{key}"] = "{word}",' for key, word in sorted(terms.items()))
    (data / "lua/inkflow_terms.lua").write_text(
        "return {\n" + "\n".join(rows) + "\n}\n", "utf8")
    for module in ("inkflow.lua", "inkflow_entries.lua", "inkflow_decode.lua"):
        shutil.copyfile(HERE / module, data / "lua" / module)


def shoudao(data):
    # Generate both spelling and preedit from the same finite syllable inventory.
    zero = dict(a="aa", ai="ai", an="an", ao="ao", ang="ay", e="ue", ei="ui",
                en="en", eng="uf", er="er", o="oo", ou="ou")
    initials = dict(sh="e", ch="i", zh="v")
    finals = dict(iu="q", ua="w", ia="w", e="e", ie="r", uan="t", ang="y", u="u",
                  i="i", o="o", uo="o", iao="p", a="a", ou="s", ao="d", eng="f",
                  uai="g", ing="g", ong="h", iong="h", an="j", en="k", ai="l",
                  ue="l", un="z", iang="x", uang="x", in_="c", v="v", ui="v",
                  ve="b", ian="n", ei="m")
    finals["in"] = finals.pop("in_")
    table = zero.copy()
    for line in (data / "cn_dicts/8105.dict.yaml").read_text("utf8").splitlines():
        parts = line.split("\t")
        if len(parts) < 2:
            continue
        syllable = parts[1]
        m = re.fullmatch("(sh|ch|zh|[bpmfdtnlgkhjqxrzcsyw])([a-z]+)", syllable)
        if m and m[2] in finals:
            table[syllable] = initials.get(m[1], m[1]) + finals[m[2]]
    schema = (data / "double_pinyin_flypy.schema.yaml").read_text("utf8")
    schema = schema.replace("double_pinyin_flypy", "double_pinyin_shoudao").replace("小鹤", "首道")
    schema = schema.replace("    - table_translator@cn_en", "    # table_translator@cn_en")
    schema = schema.split("  algebra:")[0] + "  algebra:\n"
    # Uppercase intermediates prevent collisions with unprocessed syllables.
    for syllable, code in sorted(table.items()):
        schema += f"    - xform/^{syllable}$/{code.upper()}/\n"
    schema += "    - xlit/ABCDEFGHIJKLMNOPQRSTUVWXYZ/abcdefghijklmnopqrstuvwxyz/\n"
    preedit = "".join(f"    - xform/(^|[ ']){code}(?=$|[ '])/$1{key.upper()}/\n"
                      for key, code in sorted(table.items()))
    preedit += "    - xlit/ABCDEFGHIJKLMNOPQRSTUVWXYZ/abcdefghijklmnopqrstuvwxyz/\n"
    schema = re.sub(r"  preedit_format:.*?\n\n", "  preedit_format:\n" + preedit + "\n", schema, count=1, flags=re.S)
    (data / "double_pinyin_shoudao.schema.yaml").write_text(schema, "utf8")


def prepare_data(archive, folder):
    with tarfile.open(archive) as tar:
        tar.extractall(folder, filter="data")
    src = next(folder.glob("rime-ice-*"))
    data = folder / "data"
    data.mkdir()
    for name in ["cn_dicts", "en_dicts", "opencc", "lua"]:
        shutil.copytree(src / name, data / name)
    mixed_terms(data)
    for pattern in ("*.dict.yaml", "symbols*.yaml", "LICENSE", "README.md"):
        for item in src.glob(pattern):
            shutil.copyfile(item, data / item.name)
    for schema in SCHEMAS + ["melt_eng", "radical_pinyin"]:
        if schema == "double_pinyin_shoudao":
            continue
        name = schema + ".schema.yaml"
        text = (src / name).read_text("utf8")
        if schema in SCHEMAS:
            text = text.replace("\ntranslator:\n", "\ntranslator:\n  enable_correction: true\n")
            text = text.replace("    - script_translator\n",
                                "    - script_translator\n    - lua_translator@*inkflow\n")
        if schema == FULL:
            # Ice ends with speller/algebra. Add transpositions AFTER its
            # abbreviation rules so e.g. ugo cannot create a new initial u.
            if not text.rstrip().splitlines()[-1].startswith("    - derive/"):
                raise ValueError("Unexpected end of Ice spelling rules")
            text += """
    - derive/^([jqxnlbpmtd])ian$/$1ain/
    - derive/^([bpmfdtnljqxyz])in$/$1ni/
    - derive/^([gkhzcldtsnr])uo$/u$1o/
"""
        # InkFlow's Rime translator supports scoped entries and live templates.
        text = text.replace("table_translator@custom_phrase", "lua_translator@*inkflow_entries")
        (data / name).write_text(text, "utf8")
    shoudao(data)
    default = (src / "default.yaml").read_text("utf8")
    default = re.sub("schema_list:.*?\n\n", "schema_list:\n" +
                     "".join(f"  - schema: {name}\n" for name in SCHEMAS) + "\n", default, flags=re.S)
    default = re.sub("switcher:.*?\nascii_composer:", "switcher:\n  hotkeys: []\n\nascii_composer:", default, flags=re.S)
    (data / "default.yaml").write_text(default, "utf8")
    return data


def prepare(pins, archive):
    platform = "windows" if os.name == "nt" else "linux"
    target = ROOT / "resources/rime"
    digest = hashlib.sha256(json.dumps([pins, platform]).encode())
    for path in (Path(__file__), HERE / "main.cpp", HERE / "CMakeLists.txt", HERE / "utf8.manifest",
                 HERE.parent / "bindings/generated/rime.h", HERE.parent / "bindings/generated/actions.h",
                 HERE / "schema.rs", HERE / "schemes.rs", HERE / "variants.rs", HERE / "inkflow.lua", HERE / "inkflow_entries.lua", HERE / "inkflow_decode.lua", HERE / "terms.txt", HERE / "schemes.json"):
        digest.update(path.read_bytes())
    stamp = target / "version"
    if stamp.exists() and stamp.read_text() == digest.hexdigest():
        return
    target.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target.parent) as tmp:
        folder = Path(tmp)
        url, sha = pins["ice"]
        data = prepare_data(archive("rime-ice.tar.gz", sha, url), folder)
        binary = folder / "bin"
        binary.mkdir()
        licenses = folder / "licenses"
        licenses.mkdir()
        if platform == "linux":
            for name, (url, sha) in pins["linux"].items():
                src = archive(url.split("/")[-1], sha, url)
                subprocess.run(["dpkg-deb", "-x", src, folder], check=True)
                shutil.copyfile(folder / "usr/share/doc" / name / "copyright", licenses / name)
            lib = folder / "usr/lib/x86_64-linux-gnu"
            for name in ("librime.so.1", "libglog.so.1", "libgflags.so.2.2", "libleveldb.so.1d",
                         "libyaml-cpp.so.0.8", "libmarisa.so.1", "libopencc.so.1.1",
                         "liblua5.4.so.0", "rime-plugins/librime-lua.so"):
                shutil.copyfile(lib / name, binary / Path(name).name)
            exe = binary / "inkflow-rime"
            subprocess.run(["g++", "-std=c++17", "-O2", HERE / "main.cpp", "-o", exe,
                            "-I", folder / "usr/include", "-L", lib, "-L", binary,
                            "-Wl,--no-as-needed", "-lrime", "-l:librime-lua.so",
                            "-Wl,--disable-new-dtags,-rpath,$ORIGIN"], check=True)
        else:
            url, sha = pins["windows"]
            src = archive(url.split("/")[-1], sha, url)
            subprocess.run(["tar", "-xf", src, "-C", folder], check=True)
            build = folder / "native"
            subprocess.run(["cmake", "-S", HERE, "-B", build, "-A", "x64",
                            "-DRIME_DIR=" + str(folder / "dist")], check=True)
            subprocess.run(["cmake", "--build", build, "--config", "Release"], check=True)
            exe = binary / "inkflow-rime.exe"
            shutil.copyfile(build / "Release" / exe.name, exe)
            shutil.copyfile(folder / "dist/lib/rime.dll", binary / "rime.dll")
            shutil.copyfile(folder / "version-info.txt", licenses / "version-info.txt")
            for filename in ("librime.LICENSE", "librime-lua.LICENSE"):
                shutil.copyfile(HERE / filename, licenses / filename)
        # Both platforms ship the same OpenCC dictionaries, independent of the OS installation.
        if platform == "windows":
            for name in ("libopencc-data", "libopencc1.1"):
                url, sha = pins["linux"][name]
                src = archive(url.split("/")[-1], sha, url)
                subprocess.run(["tar", "-xf", src, "-C", folder, "data.tar.zst"], check=True)
                subprocess.run(["tar", "-xf", folder / "data.tar.zst", "-C", folder,
                                "./usr/share/opencc", "./usr/share/doc/" + name], check=True)
                shutil.copyfile(folder / "usr/share/doc" / name / "copyright", licenses / name)
        for filename in ("s2t.json", "STCharacters.ocd2", "STPhrases.ocd2"):
            shutil.copyfile(folder / "usr/share/opencc" / filename, data / "opencc" / filename)
        (licenses / "sources.json").write_text(json.dumps(pins, indent=2), "utf8")
        subprocess.run([exe, "--build"], cwd=data, check=True)
        subprocess.run(["cargo", "+" + json.loads((HERE.parent / "pins.json").read_text())["rust"], "run", "--locked", "--quiet", "--manifest-path",
                        HERE / "Cargo.toml", "--bin", "inkflow-variants", "--",
                        *(data / "build" / (s + ".schema.yaml") for s in SCHEMAS)], check=True)
        if target.exists():
            shutil.rmtree(target)
        target.mkdir()
        for path in (binary, licenses, data):
            path.rename(target / path.name)
        stamp.write_text(digest.hexdigest())
