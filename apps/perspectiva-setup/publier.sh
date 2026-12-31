#!/bin/sh
# Makes the Windows programs on this computer and installs them; with --envoyer, then publishes them.
# GitHub adds what cannot be made here: Mac, Linux and iPad (.github/workflows/release.yml).
#
#   sh apps/perspectiva-setup/publier.sh             makes and installs
#   sh apps/perspectiva-setup/publier.sh --envoyer   the same, then publishes the version of Cargo.toml
set -eu
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
root=$PWD
tools=$root/target/outils
common=$root/target/publier/commun
out=$root/target/publier/sortie
mkdir -p "$tools" "$common" "$out"

if [ "${1:-}" = --envoyer ]; then
    # What is published is what is on GitHub, and nothing else.
    test -z "$(git status --porcelain)" || { echo "Des changements ne sont pas enregistrés."; exit 1; }
    git fetch -q origin main
    test "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" || { echo "main n'est pas envoyé."; exit 1; }
    test -f "docs/versions/$version.md" || { echo "docs/versions/$version.md manque."; exit 1; }
fi

# The same tools as on GitHub, checked the same way.
get() {
    [ -e "$tools/$1" ] && return
    curl -sSfL -o "$tools/$1" "$2"
    echo "$3  $tools/$1" | sha256sum -c - >/dev/null || { rm "$tools/$1"; exit 1; }
}
get trunk.zip https://github.com/trunk-rs/trunk/releases/download/v0.22.3/trunk-x86_64-pc-windows-msvc.zip \
    6ad38793f25fc47ca1c7c9722a944b0708a9faaa2207b1e51dc37d31476545ac
get about.tar.gz https://github.com/EmbarkStudios/cargo-about/releases/download/0.9.3/cargo-about-0.9.3-x86_64-pc-windows-msvc.tar.gz \
    9e2942533ef1c592c4a70bdb384cae1550a3f5fc9ae40379b6662e3d2f16fe02
unzip -oq "$tools/trunk.zip" -d "$tools/trunk"
tar -xzf "$tools/about.tar.gz" -C "$tools"

# No folder of this computer is written in what is published.
paths="--remap-path-prefix=$(cygpath -w ~/.cargo)=cargo --remap-path-prefix=$(cygpath -w ~/.rustup)=rustup --remap-path-prefix=$(cygpath -w "$root")=perspectiva"

page() {
    cd "$root/apps/perspectiva-web"
    RUSTFLAGS="$paths" CARGO_TARGET_DIR="$root/target/page" "$tools/trunk/trunk.exe" build --release --locked
    cd dist
    rm -f "$common/ipad.zip"
    /c/Windows/System32/tar.exe -a -cf "$(cygpath -w "$common/ipad.zip")" *
}
page >"$tools/page.txt" 2>&1 &
page=$!
# The C library goes inside: a new computer has not got it.
RUSTFLAGS="-C target-feature=+crt-static $paths" CARGO_TARGET_DIR="$root/target/publier" \
    cargo build --release --locked -p perspectiva-desktop -p perspectiva-mcp -p perspectiva-setup
"$tools/cargo-about-0.9.3-x86_64-pc-windows-msvc/cargo-about.exe" generate --locked --offline --workspace \
    -m Cargo.toml -c apps/perspectiva-setup/about.toml -o "$common/licences.txt" apps/perspectiva-setup/about.hbs
grep -q "^- egui " "$common/licences.txt"
wait $page || { tail -20 "$tools/page.txt"; exit 1; }

made=$root/target/publier/release
for f in "$made"/perspectiva-desktop.exe "$made"/perspectiva-mcp.exe "$made"/perspectiva-setup.exe \
    "$root"/apps/perspectiva-web/dist/* "$common/licences.txt"; do
    if grep -aiqF "\\$USERNAME\\" "$f" || grep -aiqF "/$USERNAME/" "$f"; then
        echo "Un dossier de cet ordinateur est écrit dans $f"
        exit 1
    fi
done

rm -f "$out"/*
cd target/publier
release/perspectiva-setup.exe --pack sortie/PERSPECTIVA-installation.exe \
    release/perspectiva-desktop.exe release/perspectiva-mcp.exe commun/ipad.zip commun/licences.txt
/c/Windows/System32/tar.exe -a -cf sortie/PERSPECTIVA-sans-installation.zip \
    -C release perspectiva-desktop.exe perspectiva-mcp.exe -C ../commun ipad.zip licences.txt

if tasklist //FI "IMAGENAME eq perspectiva-desktop.exe" | grep -qi perspectiva-desktop; then
    echo "PERSPECTIVA est ouvert : le fermer, puis recommencer."
    exit 1
fi
there="$(cygpath -u "$LOCALAPPDATA")/Programs/PERSPECTIVA"
MSYS_NO_PATHCONV=1 sortie/PERSPECTIVA-installation.exe /S
for f in release/perspectiva-desktop.exe release/perspectiva-mcp.exe commun/ipad.zip commun/licences.txt; do
    cmp "$there/$(basename "$f")" "$f"
done
"$there/perspectiva-mcp.exe" config claude-code >/dev/null
echo "PERSPECTIVA $version est installé sur cet ordinateur."

[ "${1:-}" = --envoyer ] || exit 0
cd "$root"
(cd "$out" && sha256sum * >SHA256SUMS.txt)
git tag "v$version"
git push -q origin "v$version"
# The previous one stays the latest until GitHub has added the other systems.
gh release create "v$version" "$out"/* --verify-tag --latest=false --title "PERSPECTIVA $version" \
    --notes-file "docs/versions/$version.md"
