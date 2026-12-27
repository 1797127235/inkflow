"""Stage two pinned GitHub archives in a fresh demo directory. Do not run in upstream trees."""

import argparse, json, shutil, tarfile, tempfile, urllib.request
from pathlib import Path

base = Path(__file__).resolve().parent
policy = json.loads((base / "pins.json").read_text())
flags = argparse.ArgumentParser()
flags.add_argument(
    "--archives",
    type=Path,
    help="existing GitHub archives named rune.tar.gz and psychoscript.tar.gz",
)
opts = flags.parse_args()
projects = ["psychoscript", "rune"]
if any((base / p).exists() for p in projects):
    raise SystemExit(
        "Dependency folder exists. Reuse it or start in a fresh extraction."
    )
with tempfile.TemporaryDirectory(dir=base) as tmp:
    tmp = Path(tmp)
    for name in projects:
        rev = policy[name]
        if len(rev) != 40 or not all(c in "0123456789abcdef" for c in rev):
            raise ValueError("Invalid pinned revision")
        arc = (opts.archives or tmp) / (name + ".tar.gz")
        if not opts.archives:
            org = "anomalyco"
            url = f"https://codeload.github.com/{org}/{name}/tar.gz/{rev}"
            print("Fetching", url, flush=True)
            with urllib.request.urlopen(url, timeout=120) as r, arc.open("wb") as out:
                shutil.copyfileobj(r, out)
        dest = tmp / (name + "-extract")
        dest.mkdir()
        with tarfile.open(arc) as tar:
            if tar.pax_headers.get("comment") != rev:
                raise ValueError("Unexpected GitHub commit id for " + name)
            tar.extractall(dest, filter="data")
        (checkout,) = dest.iterdir()
        checkout.rename(tmp / name)
    # Keep Rust sources untouched. Use the exact PsychoScript checkout instead of a Cargo Git fetch.
    manifest = tmp / "rune/Cargo.toml"
    content = manifest.read_text()
    (line,) = [
        v for v in content.splitlines() if v.startswith("psychoscript = { git = ")
    ]
    if policy["psychoscript"] not in line:
        raise ValueError("Dependency pin mismatch")
    manifest.write_text(
        content.replace(
            line,
            'psychoscript = { path = "../psychoscript/rust/crates/psychoscript", default-features = false }',
        )
    )
    for name in projects:
        (tmp / name).rename(base / name)
print("Pinned sources ready.")
