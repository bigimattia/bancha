#!/bin/sh
# Host-side installer for the Bancha COSMIC Flatpak. Do not run with sudo.
set -eu

id=io.github.bigimattia.Bancha
entry="$id.Applet.desktop"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
dest="$apps/$entry"
marker='# Managed by bancha-cosmic-setup'
scope=
bundle=
remove=0

die() { printf '%s\n' "$*" >&2; exit 1; }
usage() {
    printf '%s\n' 'Usage: sh bancha-cosmic-setup.sh [--user|--system] [--install PATH_TO_COSMIC_BUNDLE]' \
        '       sh bancha-cosmic-setup.sh --unregister'
}
while [ "$#" -gt 0 ]; do
    case "$1" in
        --user|--system) [ -z "$scope" ] || die 'Choose just one installation scope.'; scope=$1 ;;
        --install)
            [ "$#" -ge 2 ] && [ -z "$bundle" ] || die 'Supply one local COSMIC bundle.'
            bundle=$2; shift ;;
        --unregister) remove=1 ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
    shift
done
[ "$(id -u)" -ne 0 ] || die 'Run as your normal desktop user, not as root.'
managed() {
    [ ! -L "$dest" ] && [ -f "$dest" ] && grep -Fxq "$marker" "$dest"
}
if [ "$remove" = 1 ]; then
    [ -z "$scope$bundle" ] || die 'Use --unregister by itself.'
    if [ ! -e "$dest" ] && [ ! -L "$dest" ]; then exit 0; fi
    managed || die "Not removing an unmanaged launcher: $dest"
    rm -- "$dest"
    printf '%s\n' 'Removed the local launcher. The Flatpak was not changed.'
    exit 0
fi

fp=$(command -v flatpak) || die 'Flatpak is not installed.'
if [ -n "$bundle" ]; then
    [ -f "$bundle" ] || die "Bundle not found: $bundle"
    case "$bundle" in /*) ;; *) bundle="$PWD/$bundle" ;; esac
    scope=${scope:---user}
    "$fp" install "$scope" --bundle "$bundle"
fi
location() { "$fp" info "$1" --show-location "$id" 2>/dev/null; }
if [ -z "$scope" ]; then
    user_dir=$(location --user) || user_dir=
    system_dir=$(location --system) || system_dir=
    if [ -n "$user_dir" ] && [ -n "$system_dir" ]; then
        die 'Bancha is installed twice. Specify --user or --system.'
    elif [ -n "$user_dir" ]; then scope=--user
    else scope=--system
    fi
fi
dir=$(location "$scope") || die "Bancha is not installed ($scope). Install the COSMIC bundle first."
[ -x "$dir/files/bin/bancha-cosmic" ] &&
    grep -Fxq 'X-CosmicApplet=true' "$dir/files/share/applications/$entry" ||
    die 'This installation does not contain the Bancha COSMIC applet.'

if [ -e "$dest" ] || [ -L "$dest" ]; then
    if ! managed; then
        if [ ! -L "$dest" ] && [ -f "$dest" ] &&
            grep -Fxq 'X-CosmicApplet=true' "$dest" &&
            grep -Fxq "Exec=/usr/bin/flatpak run $scope --socket=inherit-wayland-socket --command=bancha-cosmic $id" "$dest"; then
            printf '%s\n' 'The existing manual Bancha launcher already works for this scope; left unchanged.'
            exit 0
        fi
        die "A differently configured local launcher already exists; left unchanged: $dest"
    fi
fi

# Automatic Flatpak export is enough only when the desktop flag and the
# applet-specific Wayland connection are both preserved.
if grep -Fxq 'X-CosmicApplet=true' "$dir/export/share/applications/$entry" 2>/dev/null &&
    grep -Eq '^sockets=([^;]*;)*inherit-wayland-socket(;|$)' "$dir/metadata" 2>/dev/null; then
    if managed; then rm -- "$dest"; fi
    printf '%s\n' 'The Flatpak already exports a usable COSMIC launcher.'
    exit 0
fi

case "$fp" in /*) ;; *) die 'Flatpak must resolve to an absolute executable path.' ;; esac
case "$fp" in *[!a-zA-Z0-9_./-]*) die 'Unsupported path to the Flatpak executable.' ;; esac
mkdir -p -- "$apps"
tmp=$(mktemp "$apps/.bancha-applet.XXXXXX")
trap 'rm -f -- "$tmp"' EXIT
cat > "$tmp" <<EOF
[Desktop Entry]
$marker
Type=Application
Name=Bancha
Comment=Controlla l’inattività dello schermo e la sospensione
Exec=$fp run $scope --socket=inherit-wayland-socket --command=bancha-cosmic $id
Icon=$id
Terminal=false
NoDisplay=true
X-CosmicApplet=true
EOF
chmod 644 "$tmp"
if managed; then
    cmp -s "$tmp" "$dest" || mv -f -- "$tmp" "$dest"
else
    ln -- "$tmp" "$dest" || die "A local launcher appeared; left it unchanged: $dest"
fi
printf '%s\n' 'Bancha is registered. Open COSMIC Settings → Desktop → Panel → Applets.'
