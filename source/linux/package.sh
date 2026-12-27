#!/usr/bin/env bash
# Package only the application and its sources. Never include local settings or build caches.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(/usr/bin/python3 -c 'import json; print(json.load(open("source/pins.json"))["version"])')
name="InkFlow-$version-Ubuntu26.04-x86_64"
output=${INKFLOW_PACKAGE_DIR:-"$PWD/build"}
mkdir -p "$output"
tmp=$(mktemp -d "$output/pack.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
dest="$tmp/$name"
mkdir "$dest"
cp --parents README.md build.sh source/linux/installer/{install,start,theme,uninstall,mcp}.sh \
    app/shortcuts.conf source/linux/installer/manage.py \
    app/assets/inkflow.svg sdk/tsconfig.json docs/*.md docs/themes/{dark,light}.png \
    docs/themes/{obsidian,liquid,sumi,aurora,mono,retro}.json \
    source/linux/extension/{extension.js,placement.js,metadata.json} \
    sdk/{README.md,example.tsx.txt,graphics.ts,sdk.tsx,types.d.ts,celadon/index.tsx,celadon/manifest.json} \
    tests/{terms.tsv,tatoeba.awk,compare.cpp,compare.sh,context.tsv,chat.awk,quality.sh,quality.tsv,check.sh,isolated.sh,ibus.sh,ibus.cpp,bus.conf,input.cpp,latency.cpp} \
    source/{Cargo.toml,Cargo.lock,README.md,engine.py,prepare.py,pins.json} source/windows/README.md source/linux/{README.md,cache.sh,kache.toml,build.sh,package.sh} \
    source/sound/{Cargo.toml,src/*.rs,samples/*.wav,samples/KEYBOARDS.md} source/desktop/{Cargo.toml,src/*.rs,src/registry.json,src/locale.json,src/bin/*.rs,src/settings/*.rs} \
    source/core/{input.h,Cargo.toml,examples/quality.rs,src/*.rs,src/bin/*.rs} \
    source/linux/plugin/{Makefile,inkflow.cpp,health.h,lookup.cpp,shortcuts.h,applications.h,keymap.h} source/linux/ibus/{engine.cpp,keys.h} source/ui/{Cargo.toml,src/*.rs} \
    source/bindings/{generate.py,spec/*,generated/*,tools/Cargo.toml,tools/Cargo.lock,tools/src/*.rs} \
    lib/{libinkflow_core.so,glibc-hwcaps/x86-64-v3/libinkflow_core.so,libinkflow.so,inkflow-lookup,inkflow-dict,inkflow-panel,inkflow-settings,inkflow-mcp,inkflow-config} "$dest"
if [[ -x lib/inkflow-ibus ]]; then
    cp lib/inkflow-ibus "$dest/lib/"
fi
# Preserve the runtime layout used by existing installations and upgrades.
cp -r "$dest/source/linux/installer" "$dest/scripts"
cp -r "$dest/source/linux/extension" "$dest/extension"
# Keep the documented launch commands available in extracted packages.
for cmd in start install theme uninstall mcp; do
    # shellcheck disable=SC2016
    printf '%s\n' '#!/bin/sh' 'exec /bin/sh "$(dirname "$0")/scripts/'"$cmd"'.sh" "$@"' > "$dest/$cmd.sh"
    chmod 755 "$dest/$cmd.sh"
done
cp docs/{appearance,typing,candidates,settings,ai,nocturne,moonrise}.png docs/input.gif docs/moonrise.json "$dest/docs/"
for theme in nocturne jade paper lilac blossom brass tide apricot bamboo terminal dusk minimal glass cyber orbit fan whale; do
    cp --parents "themes/$theme"/{index.tsx,manifest.json} "$dest"
done
cp themes/glass/palette.ts "$dest/themes/glass/"
cp --parents themes/whale/assets/*.png "$dest"
cp -r resources "$dest/"
mkdir -p "$dest/licenses"
cp source/sound/samples/KEYBOARDS.md "$dest/licenses/"
cp -r licenses/{Fcitx5-copyright,IBus-copyright,renderer,sentence-model-Apache-2.0.txt} "$dest/licenses/"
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
