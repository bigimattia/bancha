#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --locked --release
data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
bin_dir="$HOME/.local/bin"
app_dir="$data_home/applications"
id=io.github.bigimattia.Bancha.Applet
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/bancha-cosmic" "$bin_dir/bancha-cosmic"
install -d "$app_dir"
python3 - "$bin_dir/bancha-cosmic" "$id.desktop" "$app_dir/$id.desktop" <<'PY'
from pathlib import Path
import sys
exe, source, dest = sys.argv[1:]
if any(c in exe for c in '\\%`"$\n\r'):
    raise SystemExit("Percorso eseguibile non supportato dall’installer.")
Path(dest).write_text(Path(source).read_text().replace("Exec=bancha-cosmic", f'Exec="{exe}"'))
PY
printf '%s\n' 'Aggiungi Bancha da Impostazioni COSMIC → Desktop → Pannello → Applet.'
