#!/bin/sh
set -eu
cd "$(dirname "$0")"
setup="$PWD/bancha-kde-setup.sh"
widget="$PWD/widget"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export DEPLOYMENT="$tmp/deployment" LOG="$tmp/commands" XDG_DATA_HOME="$tmp/data"
export PATH="$tmp/bin:$PATH"
mkdir -p "$tmp/bin"
cat > "$tmp/bin/flatpak" <<'STUB'
#!/bin/sh
if [ "$1" = install ]; then
    printf '%s\n' "$*" >> "$LOG"
    exit 0
fi
[ "$*" = "info --system --show-location io.github.bigimattia.Bancha" ] || exit 1
printf '%s\n' "$DEPLOYMENT"
STUB
cat > "$tmp/bin/kpackagetool6" <<'STUB'
#!/bin/sh
printf '%s\n' "$*" >> "$LOG"
STUB
for tool in gdbus id; do printf '#!/bin/sh\necho 1000\n' > "$tmp/bin/$tool"; done
chmod +x "$tmp/bin/"*
if sh "$setup" >"$tmp/failure" 2>&1; then exit 1; fi
grep -q 'does not include the Plasma widget' "$tmp/failure"

pkg="$DEPLOYMENT/files/share/bancha/kde/widget"
mkdir -p "$pkg/contents/images"
cp -R "$widget/." "$pkg/"
touch "$pkg/contents/images/bancha.png"

sh "$setup"
grep -Fxq -- "--type Plasma/Applet --install $pkg" "$LOG"
mkdir -p "$XDG_DATA_HOME/plasma/plasmoids/io.github.bigimattia.Bancha"
cp "$pkg/metadata.json" "$XDG_DATA_HOME/plasma/plasmoids/io.github.bigimattia.Bancha/"
touch "$tmp/bancha-kde-test.flatpak"
sh "$setup" --system --install "$tmp/bancha-kde-test.flatpak"
grep -Fxq -- "install --system --bundle $tmp/bancha-kde-test.flatpak" "$LOG"
grep -Fxq -- "--type Plasma/Applet --upgrade $pkg" "$LOG"
