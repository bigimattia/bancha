#!/bin/sh
# Run on the host as the desktop user. The Flatpak never writes to host applet folders.
set -eu

id=io.github.bigimattia.Bancha
scope=
bundle=
desktop=
die() { printf '%s\n' "$*" >&2; exit 1; }
usage() {
    printf '%s\n' 'Usage: sh bancha-setup.sh [--user|--system] [--install BUNDLE]' \
        '                       [--desktop auto|cosmic|gnome|kde|none]'
}
while [ "$#" -gt 0 ]; do
    case "$1" in
        --user|--system) [ -z "$scope" ] || die 'Choose just one scope.'; scope=$1 ;;
        --install)
            [ "$#" -ge 2 ] && [ -z "$bundle" ] || die 'Supply one local bundle.'
            bundle=$2; shift ;;
        --desktop)
            [ "$#" -ge 2 ] && [ -z "$desktop" ] || die 'Supply one desktop.'
            desktop=$2; shift ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
    shift
done
case "${desktop:-auto}" in
    auto)
        # XDG_CURRENT_DESKTOP is a colon-separated list, not a substring.
        desktop=none
        old_ifs=$IFS
        IFS=:
        set -f
        for de in ${XDG_CURRENT_DESKTOP:-}; do
            case "$de" in
                [Cc][Oo][Ss][Mm][Ii][Cc]) desktop=cosmic; break ;;
                [Gg][Nn][Oo][Mm][Ee]) desktop=gnome; break ;;
                [Kk][Dd][Ee]|[Pp][Ll][Aa][Ss][Mm][Aa]) desktop=kde; break ;;
            esac
        done
        set +f
        IFS=$old_ifs
        ;;
    cosmic|gnome|kde|none) ;;
    *) die 'Choose auto, cosmic, gnome, kde or none.' ;;
esac
[ "$(id -u)" -ne 0 ] || die 'Use your normal desktop user, not root.'
command -v flatpak >/dev/null || die 'Flatpak is not installed.'
location() { flatpak info "$1" --show-location "$id" 2>/dev/null; }
if [ -z "$scope" ]; then
    user_dir=$(location --user) || user_dir=
    system_dir=$(location --system) || system_dir=
    if [ -n "$user_dir" ] && [ -n "$system_dir" ]; then
        die 'Bancha is installed twice. Specify --user or --system.'
    elif [ -n "$user_dir" ]; then scope=--user
    elif [ -n "$system_dir" ]; then scope=--system
    else scope=--user
    fi
fi
if [ -n "$bundle" ]; then
    [ -f "$bundle" ] || die "Bundle not found: $bundle"
    case "$bundle" in /*) ;; *) bundle="$PWD/$bundle" ;; esac
    flatpak install "$scope" --bundle "$bundle"
fi
dir=$(location "$scope") || die "Bancha is not installed ($scope)."
if [ "$desktop" = none ]; then
    printf '%s\n' 'Bancha is installed. No desktop applet was registered.'
    exit 0
fi
setup="$dir/files/share/bancha/setup/$desktop.sh"
[ -f "$setup" ] && [ ! -L "$setup" ] || die 'This installation does not include universal setup. Install Bancha 0.3.2 or newer.'
exec /bin/sh "$setup" "$scope"
