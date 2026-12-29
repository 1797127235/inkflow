#!/usr/bin/env bash
# Package only the application and its sources. Never include local settings or build caches.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(/usr/bin/python3 -c 'import tomllib; print(tomllib.load(open("source/Cargo.toml", "rb"))["workspace"]["package"]["version"])')
name="InkFlow-$version-Ubuntu26.04-x86_64"
output=${INKFLOW_PACKAGE_DIR:-"$PWD/build"}
mkdir -p "$output"
tmp=$(mktemp -d "$output/pack.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
dest="$tmp/$name"
mkdir "$dest"
source source/linux/artifacts.sh
cp --parents README.md tasks/{plan,todo,ARCHITECTURE_AUDIT,PLATFORM_AND_PLUGINS}.md build.sh source/linux/installer/{install,start,uninstall,mcp}.sh \
    app/shortcuts.conf source/linux/installer/manage.py \
    app/assets/inkflow.svg sdk/tsconfig.json docs/*.md docs/themes/{dark,light}.png \
    docs/themes/{obsidian,liquid,sumi,aurora,mono,retro,eclipse}.json \
    source/linux/extension/{extension.js,placement.js,windows.js,bounds.js,metadata.json} \
    sdk/{README.md,native.json,shader.json,example.tsx.txt,graphics.ts,sdk.tsx,types.d.ts,celadon/index.tsx,celadon/manifest.json} \
    source/{Cargo.toml,Cargo.lock,README.md,build_paths.py,engine.py,prepare.py,pins.json,themes.txt} source/windows/README.md source/linux/{README.md,artifacts.sh,cache.sh,kache.toml,build.sh,package.sh} \
    plugins/{README.md,dictation/*,sounds/*,pet/*} source/plugins/{Cargo.toml,project.rs,native.js,src/*.rs,*.h} source/voice/{Cargo.toml,bpe.vocab,build.rs,src/*.rs,recognizer.c,windows.cpp,README.md} \
    source/sound/{Cargo.toml,src/*.rs,samples/*.wav,samples/KEYBOARDS.md} source/desktop/{Cargo.toml,src/*.rs,src/*.lua,src/registry.json,src/locale.json,src/bin/*.rs,src/settings/*.rs} \
    source/rime/{Cargo.toml,SDK.md,schema.rs,variants.rs,CMakeLists.txt,main.cpp,prepare.py,schemes.rs,schemes.json,inkflow.lua,inkflow_entries.lua,inkflow_decode.lua,terms.txt,utf8.manifest,*.LICENSE} source/services/{Cargo.toml,src/*.rs} source/core/{input.h,actions.h,Cargo.toml,examples/quality.rs,src/*.rs,src/bin/*.rs} \
    source/linux/plugin/{Makefile,inkflow.cpp,health.h,lookup.cpp,shortcuts.h,applications.h,keymap.h} source/linux/ibus/{engine.cpp,keys.h} source/ui/{Cargo.toml,src/*.rs} \
    source/bindings/{generate.py,spec/*,generated/*,tools/Cargo.toml,tools/Cargo.lock,tools/src/*.rs} \
    "${artifacts[@]/#/lib/}" "$dest"
cp -r "$dest/source/linux/installer" "$dest/scripts"
cp -r "$dest/source/linux/extension" "$dest/extension"
# Keep the documented launch commands available in extracted packages.
for cmd in start install uninstall mcp; do
    # shellcheck disable=SC2016
    printf '%s\n' '#!/bin/sh' 'exec /bin/sh "$(dirname "$0")/scripts/'"$cmd"'.sh" "$@"' > "$dest/$cmd.sh"
    chmod 755 "$dest/$cmd.sh"
done
cp docs/{appearance,typing,candidates,settings,ai,nocturne,moonrise}.png docs/input.gif docs/moonrise.json "$dest/docs/"
PYTHONPATH=source /usr/bin/python3 -B -c 'import sys; from pathlib import Path; from engine import copy_themes; copy_themes(Path(sys.argv[1]))' "$dest"
cp --parents -r resources/{rime,voice,licenses/voice} "$dest/"
mkdir -p "$dest/licenses"
cp source/sound/samples/KEYBOARDS.md "$dest/licenses/"
cp -r licenses/{Fcitx5-copyright,IBus-copyright,renderer} "$dest/licenses/"
/usr/bin/python3 -B source/engine.py --notices "$dest/licenses/rust"
if [[ -n "$(find "$dest" -type l -print -quit)" ]]; then
    echo "Refusing to package symlinks" >&2
    exit 1
fi
(
    cd "$dest"
    find . -type f ! -path './SHA256SUMS' -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > SHA256SUMS
    sha256sum --quiet --check SHA256SUMS
)
tar --owner=0 --group=0 --numeric-owner --sort=name -C "$tmp" -cf - "$name" | gzip -n -4 > "$tmp/$name.tar.gz"
mv "$tmp/$name.tar.gz" "$output/"
sha256sum "$output/$name.tar.gz"
