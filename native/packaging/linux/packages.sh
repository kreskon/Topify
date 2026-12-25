#!/usr/bin/env bash
# Topify as a .deb and an .rpm (native/DECISIONS.md D129, D141), from the same two binaries as the
# AppImage. Neither bundles a library: each names what it loads, by package (dpkg-shlibdeps) or by
# soname (rpmbuild reads the ELF files), so the system's package manager brings libmpv 2, WebKitGTK
# 4.1 and a new enough glibc (2.39, the build host's). The binaries live in /usr/lib/topify-native,
# where the app finds topify-login beside itself, with /usr/bin/topify-native linked to it. A
# package copy never updates itself (update.rs: no AppImage, nothing to swap); its banner opens the
# release page.
#
# The package is `topify`, the classic app's name, so installing it upgrades that one in place, and
# it takes the place of the betas' `topify-native`. What a user of the classic package may point at
# stays: `topify.desktop` (a pinned launcher) and /usr/bin/topify-app (their login entry).
#
#   native/packaging/linux/packages.sh <folder holding topify-native and topify-login> <out folder>
#
# Writes <out>/topify-native-x86_64.deb and .rpm. Needs dpkg-dev and rpm, and the libraries the
# binaries load installed as packages: dpkg-shlibdeps asks dpkg which package holds each one.
set -euo pipefail
[ $# = 2 ] || { echo "usage: $0 <bin folder> <out folder>" >&2; exit 2; }
BIN="$(cd "$1" && pwd)"
mkdir -p "$2"
OUT="$(cd "$2" && pwd)"
HERE="$(cd "$(dirname "$0")" && pwd)"
ICONS="$HERE/../../../assets/icons"
VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$HERE/../../Cargo.toml" | head -n 1)"
# semver's prerelease hyphen is a tilde in both formats, which sorts it before the release:
# 2.0.0~beta.9 < 2.0.0~beta.10 < 2.0.0. A hyphen would be a Debian revision and is refused by rpm.
PV="${VERSION/-/\~}"
SUMMARY="Desktop YouTube Music client"
ABOUT="Plays YouTube Music without a browser or ads, with your library, synced lyrics, karaoke and
listening together with friends."

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
root="$work/root"
install -Dm755 "$BIN/topify-native" "$root/usr/lib/topify-native/topify-native"
install -Dm755 "$BIN/topify-login" "$root/usr/lib/topify-native/topify-login"
mkdir -p "$root/usr/bin"
ln -s ../lib/topify-native/topify-native "$root/usr/bin/topify-native"
ln -s topify-native "$root/usr/bin/topify-app"
install -Dm644 "$HERE/topify-native.desktop" "$root/usr/share/applications/topify.desktop"
# The window's app id: KWin and the portals look for a file of that name. Hidden, and without the
# window class, so docks match the window to topify.desktop, nor `topify://`, which that one opens.
sed -e 's/^StartupWMClass=.*/NoDisplay=true/' -e '/^MimeType=/d' "$HERE/topify-native.desktop" \
  > "$root/usr/share/applications/topify-native.desktop"
for icon in 32:32x32 64:64x64 128:128x128 256:128x128@2x 512:icon; do
  install -Dm644 "$ICONS/${icon#*:}.png" "$root/usr/share/icons/hicolor/${icon%%:*}x${icon%%:*}/apps/topify-native.png"
done

# Vulkan is opened at run time, so neither format finds it; without it wgpu falls back to GL (EGL,
# which WebKit brings), hence only recommended.

# .deb. dpkg-shlibdeps wants a debian/control to read, whatever it says.
mkdir -p "$work/debian" "$root/DEBIAN"
printf 'Source: topify\n\nPackage: topify\nArchitecture: amd64\n' > "$work/debian/control"
depends="$(cd "$work" && dpkg-shlibdeps -O \
  -eroot/usr/lib/topify-native/topify-native -eroot/usr/lib/topify-native/topify-login \
  | sed -n 's/^shlibs:Depends=//p')"
[ -n "$depends" ] || { echo "dpkg-shlibdeps found no dependencies" >&2; exit 1; }
cat > "$root/DEBIAN/control" <<EOF
Package: topify
Version: $PV
Architecture: amd64
Maintainer: Topify <https://github.com/kreskon/Topify/issues>
Installed-Size: $(du -sk --exclude=DEBIAN "$root" | cut -f1)
Depends: $depends
Recommends: libvulkan1
Provides: topify-native
Conflicts: topify-native
Replaces: topify-native
Section: sound
Priority: optional
Homepage: https://topify.kreskon.com
Description: $SUMMARY
$(printf '%s\n' "$ABOUT" | sed 's/^/ /')
EOF
dpkg-deb --root-owner-group -Zxz --build "$root" "$OUT/topify-native-x86_64.deb" >/dev/null
rm -r "$root/DEBIAN"

# .rpm. Requires come from the ELF files (libmpv.so.2()(64bit), libc.so.6(GLIBC_2.39)(64bit), ...).
# The binaries are already stripped: no debuginfo package, no build-id links, no brp scripts.
cat > "$work/topify.spec" <<EOF
Name: topify
Version: $PV
Release: 1
Summary: $SUMMARY
License: GPL-3.0-or-later
URL: https://topify.kreskon.com
Recommends: libvulkan.so.1()(64bit)
Provides: topify-native = %{version}-%{release}
Obsoletes: topify-native <= %{version}
%global debug_package %{nil}
%global _build_id_links none
%global __os_install_post %{nil}
%global _binary_payload w19.zstdio

%description
$ABOUT

%install
cp -a "$root/." "%{buildroot}/"

%files
/usr/bin/topify-app
/usr/bin/topify-native
/usr/lib/topify-native
/usr/share/applications/topify.desktop
/usr/share/applications/topify-native.desktop
/usr/share/icons/hicolor/*/apps/topify-native.png
EOF
rpmbuild --quiet -bb --target x86_64 --define "_topdir $work/rpm" "$work/topify.spec"
mv "$work"/rpm/RPMS/x86_64/topify-*.rpm "$OUT/topify-native-x86_64.rpm"

# One entry in the app menu, not two.
grep -x NoDisplay=true "$root/usr/share/applications/topify-native.desktop" >/dev/null \
  || { echo "topify-native.desktop is not hidden" >&2; exit 1; }
# One program for a Listen Together invite's link.
[ "$(grep -lx 'MimeType=x-scheme-handler/topify;' "$root"/usr/share/applications/*.desktop)" = \
  "$root/usr/share/applications/topify.desktop" ] \
  || { echo "topify.desktop alone should open topify://" >&2; exit 1; }
# What a user installs: each holds the app where the launcher points, and asks for libmpv.
dpkg-deb -c "$OUT/topify-native-x86_64.deb" | grep -E ' \./usr/lib/topify-native/topify-native$' >/dev/null \
  || { echo "the .deb holds no usr/lib/topify-native/topify-native" >&2; exit 1; }
dpkg-deb -f "$OUT/topify-native-x86_64.deb" Depends | grep libmpv2 >/dev/null \
  || { echo "the .deb does not depend on libmpv2" >&2; exit 1; }
rpm -qlp "$OUT/topify-native-x86_64.rpm" | grep -x /usr/lib/topify-native/topify-native >/dev/null \
  || { echo "the .rpm holds no /usr/lib/topify-native/topify-native" >&2; exit 1; }
rpm -qRp "$OUT/topify-native-x86_64.rpm" | grep -x "libmpv.so.2()(64bit)" >/dev/null \
  || { echo "the .rpm does not require libmpv.so.2" >&2; exit 1; }
ls -l "$OUT"/topify-native-x86_64.{deb,rpm}
