#!/bin/sh
# Installs Bancha's host-side GNOME Shell extension from the installed Flatpak.
set -eu
uuid=bancha@bigimattia.github.io
app=io.github.bigimattia.Bancha
root="${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions"
dest="$root/$uuid"
marker="$dest/.bancha-managed"
scope=
bundle=
remove=0
die() { printf '%s\n' "$*" >&2; exit 1; }
usage() {
    printf '%s\n' 'Usage: sh bancha-gnome-setup.sh [--user|--system] [--install PATH_TO_GNOME_BUNDLE]' \
        '       sh bancha-gnome-setup.sh --unregister'
}
while [ "$#" -gt 0 ]; do
    case "$1" in
        --user|--system) [ -z "$scope" ] || die 'Choose just one installation scope.'; scope=$1 ;;
        --install)
            [ "$#" -ge 2 ] && [ -z "$bundle" ] || die 'Supply one local GNOME bundle.'
            bundle=$2; shift ;;
        --unregister) remove=1 ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
    shift
done
[ "$(id -u)" -ne 0 ] || die 'Use your normal desktop user, not root.'
managed() {
    [ ! -L "$dest" ] && [ -d "$dest" ] && [ ! -L "$marker" ] && [ -f "$marker" ] &&
        grep -Fxq "$uuid" "$marker"
}
if [ "$remove" = 1 ]; then
    [ -z "$scope$bundle" ] || die 'Use --unregister by itself.'
    if [ ! -e "$dest" ] && [ ! -L "$dest" ]; then exit 0; fi
    managed || die "Not removing an unmanaged extension: $dest"
    if command -v gnome-extensions >/dev/null 2>&1; then
        gnome-extensions disable "$uuid" >/dev/null 2>&1 || true
    fi
    rm -f -- "$dest/extension.js" "$dest/metadata.json" "$dest/icon.png" "$marker"
    rmdir -- "$dest" || true
    printf '%s\n' 'Removed the local Bancha extension. The Flatpak was not changed.'
    exit 0
fi
if [ -e "$dest" ] || [ -L "$dest" ]; then
    managed || die "A differently configured local extension exists; left unchanged: $dest"
fi
command -v flatpak >/dev/null || die 'Flatpak is not installed.'
if [ -n "$bundle" ]; then
    [ -f "$bundle" ] || die "Bundle not found: $bundle"
    case "$bundle" in /*) ;; *) bundle="$PWD/$bundle" ;; esac
    scope=${scope:---user}
    flatpak install "$scope" --bundle "$bundle"
fi
location() { flatpak info "$1" --show-location "$app" 2>/dev/null; }
if [ -z "$scope" ]; then
    user_dir=$(location --user) || user_dir=
    system_dir=$(location --system) || system_dir=
    if [ -n "$user_dir" ] && [ -n "$system_dir" ]; then
        die 'Bancha is installed twice. Specify --user or --system.'
    elif [ -n "$user_dir" ]; then scope=--user
    else scope=--system
    fi
fi
dir=$(location "$scope") || die "Bancha is not installed ($scope). Install the GNOME bundle first."
src="$dir/files/share/bancha/gnome"
for file in extension.js metadata.json icon.png; do
    [ -f "$src/$file" ] && [ ! -L "$src/$file" ] || die "Missing GNOME payload: $file"
done
grep -Eq '"uuid"[[:space:]]*:[[:space:]]*"bancha@bigimattia\.github\.io"' "$src/metadata.json" ||
    die 'Unexpected extension identifier.'
mkdir -p -- "$root"
stage=$(mktemp -d "$root/.bancha-stage.XXXXXX")
trap 'rm -rf -- "$stage"' EXIT
for file in extension.js metadata.json icon.png; do
    install -m644 -- "$src/$file" "$stage/$file"
done
printf '%s\n' "$uuid" > "$stage/.bancha-managed"
chmod 755 "$stage"
if managed; then
    for file in extension.js metadata.json icon.png; do
        mv -fT -- "$stage/$file" "$dest/$file"
    done
else
    # -T avoids moving the staging directory inside an existing destination.
    mv -nT -- "$stage" "$dest"
    [ ! -d "$stage" ] || die "An extension appeared; left it unchanged: $dest"
fi
printf '%s\n' "Bancha extension registered for your user."
if command -v gnome-extensions >/dev/null 2>&1 && gnome-extensions enable "$uuid" 2>/dev/null; then
    printf '%s\n' 'Enable requested. On upgrade, log out and back in to load the new code.'
else
    printf '%s\n' "Log out and back in, then run: gnome-extensions enable $uuid"
fi
