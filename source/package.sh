#!/usr/bin/env bash
# Package only the application and its sources. Never include local settings or build caches.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(/usr/bin/python3 -c 'import json; print(json.load(open("source/pins.json"))["version"])')
name="InkFlow-$version-Ubuntu26.04-x86_64"
mkdir -p build
tmp=$(mktemp -d "$PWD/build/pack.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
dest="$tmp/$name"
mkdir "$dest"
cp --parents README.md build.sh scripts/{install,start,theme,try,uninstall}.sh \
    app/shortcuts.conf app/vocabulary.txt app/lexicon.py app/diagnostics.py app/dictionaries/*.tsv app/{center,composer,designer,gallery,library,manage,preview,scenes,studio,theme,trial,visual}.py \
    app/assets/{inkflow,lake}.svg sdk/tsconfig.json docs/*.md \
    extension/{extension.js,placement.js,metadata.json} \
    sdk/{README.md,example.tsx.txt,graphics.ts,sdk.tsx,types.d.ts,celadon/index.tsx,celadon/manifest.json} \
    tests/{check.sh,test_themes.py,input.cpp,latency.cpp} \
    source/{README.md,prepare.py,engine.py,build.sh,package.sh,pins.json} \
    source/core/{input.h,Cargo.toml,Cargo.lock,src/*.rs,src/bin/*.rs} \
    source/plugin/{inkflow.cpp,health.h,lookup.cpp,shortcuts.h,applications.h} source/ui/{Cargo.toml,Cargo.lock,src/*.rs} \
    source/bindings/{generate.py,spec/*,generated/*,tools/Cargo.toml,tools/Cargo.lock,tools/src/*.rs} \
    lib/{libinkflow_core.so,glibc-hwcaps/x86-64-v3/libinkflow_core.so,libinkflow.so,inkflow-lookup,inkflow-dict,inkflow-panel} "$dest"
# Keep the documented launch commands available in extracted packages.
for cmd in start install theme try uninstall; do
    printf '%s\n' '#!/bin/sh' 'exec /bin/sh "$(dirname "$0")/scripts/'"$cmd"'.sh" "$@"' > "$dest/$cmd.sh"
    chmod 755 "$dest/$cmd.sh"
done
cp docs/{preview,typing,candidates,settings}.png docs/input.gif "$dest/docs/"
for theme in jade paper lilac blossom brass tide apricot bamboo terminal dusk minimal glass cyber orbit fan; do
    cp --parents "themes/$theme"/{index.tsx,manifest.json} "$dest"
done
cp themes/glass/palette.ts "$dest/themes/glass/"
cp -r resources "$dest/"
mkdir -p "$dest/licenses"
cp -r licenses/{Fcitx5-copyright,renderer,sentence-model-Apache-2.0.txt} "$dest/licenses/"
/usr/bin/python3 -B source/engine.py --notices "$dest/licenses/input"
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
mv "$tmp/$name.tar.gz" build/
sha256sum "build/$name.tar.gz"
