#!/bin/sh
# Install/register the Bancha Plasma 6 widget as the current desktop user.
set -eu

id=io.github.bigimattia.Bancha
scope=
bundle=
die() { printf '%s\n' "$*" >&2; exit 1; }
usage() {
    printf '%s\n' 'Usage: sh bancha-kde-setup.sh [--user|--system] [--install PATH_TO_KDE_BUNDLE]'
}
while [ "$#" -gt 0 ]; do
    case "$1" in
        --user|--system) [ -z "$scope" ] || die 'Choose just one installation scope.'; scope=$1 ;;
        --install)
            [ "$#" -ge 2 ] && [ -z "$bundle" ] || die 'Supply one local KDE bundle.'
            bundle=$2; shift ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
    shift
done
[ "$(id -u)" -ne 0 ] || die 'Run as your desktop user, not as root.'
for cmd in flatpak kpackagetool6 gdbus; do
    command -v "$cmd" >/dev/null || die "Required tool missing: $cmd"
done

if [ -n "$bundle" ]; then
    [ -f "$bundle" ] || die "Bundle not found: $bundle"
    case "$bundle" in /*) ;; *) bundle="$PWD/$bundle" ;; esac
    scope=${scope:---user}
    flatpak install "$scope" --bundle "$bundle"
fi
location() { flatpak info "$1" --show-location "$id" 2>/dev/null; }
if [ -z "$scope" ]; then
    user_dir=$(location --user) || user_dir=
    system_dir=$(location --system) || system_dir=
    if [ -n "$user_dir" ] && [ -n "$system_dir" ]; then
        die 'Bancha is installed twice. Specify --user or --system.'
    elif [ -n "$user_dir" ]; then scope=--user
    else scope=--system
    fi
fi
dir=$(location "$scope") || die "Bancha is not installed ($scope). Install the KDE bundle first."
widget="$dir/files/share/bancha/kde/widget"
[ -f "$widget/metadata.json" ] && [ -f "$widget/contents/ui/main.qml" ] &&
    [ -f "$widget/contents/images/bancha.png" ] ||
    die 'This Bancha installation does not include the Plasma widget.'

data=${XDG_DATA_HOME:-$HOME/.local/share}
existing="$data/plasma/plasmoids/$id"
[ ! -L "$existing" ] || die "Refusing to overwrite a symlink: $existing"
if [ -e "$existing" ]; then
    [ -f "$existing/metadata.json" ] || die "A non-widget path already exists: $existing"
    kpackagetool6 --type Plasma/Applet --upgrade "$widget"
else
    kpackagetool6 --type Plasma/Applet --install "$widget"
fi
printf '%s\n' 'Bancha is registered. Open Plasma Edit Mode → Add Widgets → Bancha.'
