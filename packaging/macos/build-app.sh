#!/usr/bin/env bash
# Builds target/ytmu-<version>-macos-arm64.zip, with ytmu.app in it, for Macs
# with Apple silicon. First: brew install mpv dylibbundler
#
# Homebrew's libraries are made for the macOS version they are installed on, so
# the app needs that version or a newer one.
set -euo pipefail
cd "$(dirname "$0")/../.."

cargo build --release --locked

version=$(cargo pkgid -p ytmu | sed 's/.*[#@]//')
work=target/macos
app=$work/ytmu.app
contents=$app/Contents
rm -rf "$work"
mkdir -p "$contents/MacOS" "$contents/Resources" "$contents/Frameworks"

cp target/release/ytmu "$contents/MacOS/ytmu"
cp packaging/macos/ytmu.icns "$contents/Resources/ytmu.icns"
cp -R packaging/licenses "$contents/Resources/licenses"
mkdir "$contents/Resources/licenses/mpv"
cp "$(brew --prefix mpv)"/{LICENSE*,Copyright} "$contents/Resources/licenses/mpv/"
sed -e "s/@VERSION@/$version/" -e "s/@MACOS@/$(sw_vers -productVersion | cut -d. -f1).0/" \
    packaging/macos/Info.plist > "$contents/Info.plist"

# uv installs Python and yt-dlp on ytmu's first start.
uv=uv-aarch64-apple-darwin
(
    cd "$work"
    curl -fsSLO "https://github.com/astral-sh/uv/releases/latest/download/$uv.tar.gz"
    curl -fsSLO "https://github.com/astral-sh/uv/releases/latest/download/$uv.tar.gz.sha256"
    shasum -a 256 -c "$uv.tar.gz.sha256"
    tar -xzf "$uv.tar.gz"
)
cp "$work/$uv/uv" "$contents/MacOS/uv"

frameworks=@executable_path/../Frameworks/

# Copies libmpv and every library it uses into the app, and makes them find each
# other there. Without input, it stops if it can't find one.
dylibbundler --create-dir --overwrite-files --bundle-deps \
    --search-path "$(brew --prefix)/lib" \
    --fix-file "$contents/MacOS/ytmu" \
    --dest-dir "$contents/Frameworks" \
    --install-path "$frameworks" < /dev/null

# It also adds that folder to the search paths of each library, sometimes twice,
# and macOS refuses to load a library with the same path twice. They aren't
# needed, as the libraries are now found by their full path.
for file in "$contents/MacOS/ytmu" "$contents/Frameworks"/*.dylib; do
    while otool -l "$file" | grep -qF "path $frameworks (offset"; do
        install_name_tool -delete_rpath "$frameworks" "$file"
    done
done

# Apple silicon only runs signed programs. "-" signs without an Apple account, so
# macOS still warns when the app was downloaded.
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"

package="target/ytmu-$version-macos-arm64.zip"
rm -f "$package"
ditto -c -k --keepParent "$app" "$package"
echo "Built $package"
