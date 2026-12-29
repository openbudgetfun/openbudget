#!/usr/bin/env bash
# Turns the folder package.sh laid out into the files people download:
#
#   macOS    .tar.gz with the OpenBudget app
#   Linux    .tar.gz with bin, lib and share, and a .deb that installs them
#   Windows  .zip with the programs, and an .exe that installs them
#
# usage: archive.sh <macos|linux|windows> <package folder> <name> <output folder>
#   <name> is openbudget-app-<target>-v<version>
set -euo pipefail

platform="$1" name="$3"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
package="$(cd "$2" && pwd)"
version="${name##*-v}"
[[ $name =~ ^openbudget-app-[a-z0-9_-]+-v[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
	echo "archive: unexpected name $name" >&2
	exit 1
}
mkdir -p "$4"
out="$(cd "$4" && pwd)"

# The .deb puts bin, lib and share in /usr. Its dependencies are read from the
# program, so they name what it was really linked against.
deb() {
	local work architecture depends
	work="$(mktemp -d)"
	architecture="$(dpkg --print-architecture)"
	mkdir -p "$work/debian" "$work/root/DEBIAN" "$work/root/usr/share/doc/openbudget"
	cp -R "$package/." "$work/root/usr"
	cp "$here/../../LICENSE" "$work/root/usr/share/doc/openbudget/copyright"
	printf 'Source: openbudget\n\nPackage: openbudget\nArchitecture: any\n' >"$work/debian/control"
	depends="$(cd "$work" && dpkg-shlibdeps -O root/usr/lib/openbudget/openbudget-app)"
	cat >"$work/root/DEBIAN/control" <<-CONTROL
		Package: openbudget
		Version: $version
		Architecture: $architecture
		Maintainer: OpenBudget <support@kickjump.co>
		Installed-Size: $(du -sk --apparent-size "$work/root/usr" | cut -f1)
		Depends: ${depends#shlibs:Depends=}
		Recommends: gnome-keyring | org.freedesktop.secrets, xdg-utils
		Section: misc
		Priority: optional
		Homepage: https://openbudget.fun
		Description: Envelope budgeting, books and tax preparation
		 The OpenBudget app, and the openbudget command for a terminal.
	CONTROL
	chmod -R u=rwX,go=rX "$work/root"
	# xz, because Debian's dpkg could not always read Ubuntu's default.
	dpkg-deb --root-owner-group -Zxz --build "$work/root" "$out/$name.deb"
	dpkg-deb --info "$out/$name.deb"
	rm -rf "$work"
}

case "$platform" in
macos)
	# Without the variable, tar adds a ._ file for each extended attribute.
	COPYFILE_DISABLE=1 tar -czf "$out/$name.tar.gz" -C "$package" ./OpenBudget.app
	;;
linux)
	app="$package/lib/openbudget/openbudget-app"
	# The name says gnu: the app needs glibc and GTK from the system.
	interpreter="$(readelf --program-headers "$app" | grep 'program interpreter')"
	echo "$interpreter"
	[[ $name == *-unknown-linux-gnu-* && $interpreter == *ld-linux* ]]
	tar --sort=name --owner=0 --group=0 --numeric-owner -czf "$out/$name.tar.gz" \
		-C "$package" bin lib share
	deb
	;;
windows)
	# A new Windows does not have the Visual C++ runtime.
	if grep -aiq 'vcruntime140' "$package/OpenBudgetApp.exe" "$package/openbudget.exe"; then
		echo "archive: a program needs the Visual C++ runtime" >&2
		exit 1
	fi
	# Signing for Windows goes here, once there is a certificate: first
	# OpenBudgetApp.exe and openbudget.exe, before either file is built from
	# them, then the installer that Inno Setup writes below.
	(cd "$package" && 7z a -bso0 -tzip "$(cygpath -w "$out/$name.zip")" .)
	MSYS2_ARG_CONV_EXCL='*' "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" /Qp \
		"/DVersion=$version" "/DPackage=$(cygpath -w "$package")" \
		"/O$(cygpath -w "$out")" "/F$name" "$(cygpath -w "$here/installer.iss")"
	;;
*)
	echo "archive: unknown platform $platform" >&2
	exit 1
	;;
esac
bash "$here/../../scripts/checksums.sh" "$out" "$name"
