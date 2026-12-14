#!/bin/sh
set -eu
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export TEST_TREE="$tmp"
export XDG_DATA_HOME="$tmp/data"
export PATH="$tmp/bin:$PATH"
mkdir -p "$tmp/bin" "$tmp/deployment/files/share/bancha/gnome"
payload="$tmp/deployment/files/share/bancha/gnome"
cp extension.js metadata.json "$payload"
printf 'mock\n' > "$payload/icon.png"
cat > "$tmp/bin/flatpak" <<'MOCK'
#!/bin/sh
[ "$#" = 4 ] && [ "$1" = info ] && [ "$2" = --system ] &&
    [ "$3" = --show-location ] && [ "$4" = io.github.bigimattia.Bancha ] || exit 1
printf '%s/deployment\n' "$TEST_TREE"
MOCK
cat > "$tmp/bin/gnome-extensions" <<'MOCK'
#!/bin/sh
exit 1
MOCK
cat > "$tmp/bin/id" <<'MOCK'
#!/bin/sh
[ "$1" = -u ] || exit 1
printf '1000\n'
MOCK
chmod +x "$tmp/bin/"*
sh bancha-gnome-setup.sh
dest="$XDG_DATA_HOME/gnome-shell/extensions/bancha@bigimattia.github.io"
cmp "$dest/extension.js" "$payload/extension.js"
cmp "$dest/metadata.json" "$payload/metadata.json"
cmp "$dest/icon.png" "$payload/icon.png"
printf '\n// New version\n' >> "$payload/extension.js"
sh bancha-gnome-setup.sh --system
cmp "$dest/extension.js" "$payload/extension.js"
sh bancha-gnome-setup.sh --unregister
[ ! -e "$dest" ]
mkdir -p "$dest"
printf 'unmanaged\n' > "$dest/metadata.json"
! sh bancha-gnome-setup.sh --system
! sh bancha-gnome-setup.sh --unregister
grep -qx unmanaged "$dest/metadata.json"
printf 'GNOME registration tests passed.\n'
