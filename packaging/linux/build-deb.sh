#!/usr/bin/env bash
# Builds target/ytmu_<version>_<architecture>.deb for the Debian or Ubuntu
# release this runs on.
set -euo pipefail
cd "$(dirname "$0")/../.."

cargo build --release --locked

version=$(cargo pkgid -p ytmu | sed 's/.*[#@]//')
architecture=$(dpkg --print-architecture)
package="target/ytmu_${version}_${architecture}.deb"
icons=$(cargo metadata --format-version 1 --locked |
    python3 -I -c 'import json, sys
for p in json.load(sys.stdin)["packages"]:
    if p["name"] == "gpui-kit-assets": print(p["manifest_path"])')

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/root"

install -Dm755 target/release/ytmu "$root/usr/bin/ytmu"
strip "$root/usr/bin/ytmu"
install -Dm644 packaging/linux/ytmu.desktop "$root/usr/share/applications/ytmu.desktop"
install -Dm644 packaging/linux/ytmu.svg "$root/usr/share/icons/hicolor/scalable/apps/ytmu.svg"
install -Dm644 packaging/linux/copyright "$root/usr/share/doc/ytmu/copyright"
install -Dm644 "$(dirname "$icons")/LICENSE-LUCIDE" "$root/usr/share/doc/ytmu/LICENSE-LUCIDE"

# Finds the packages with the libraries that ytmu is linked to. It insists on a
# debian/control file, but doesn't need anything in it.
mkdir "$work/debian"
touch "$work/debian/control"
linked=$(cd "$work" && dpkg-shlibdeps -O root/usr/bin/ytmu | sed 's/^shlibs:Depends=//')
# These are only looked for when ytmu runs, so they have to be listed here.
loaded="libvulkan1, libwayland-client0, libwayland-cursor0, libwayland-egl1"

mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<EOF
Package: ytmu
Version: $version
Architecture: $architecture
Maintainer: i-see-pixels <i-see-pixels@users.noreply.github.com>
Homepage: https://github.com/i-see-pixels/ytmu
Section: sound
Priority: optional
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $linked, $loaded, python3, python3-venv
Recommends: mesa-vulkan-drivers
Description: music player for YouTube
 Searches YouTube Music for songs and plays them, without video.
 .
 On its first start, ytmu downloads yt-dlp and other tools (about 60 MB) to
 ~/.local/share/ytmu. It updates them weekly.
EOF

dpkg-deb --root-owner-group --build "$root" "$package"
