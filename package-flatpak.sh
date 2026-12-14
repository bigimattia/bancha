#!/bin/sh
set -eu
cd "$(dirname "$0")"
case "${1:-}" in
  ""|--bundle|--bundle-only) [ "$#" -le 1 ] || exit 2 ;;
  *) echo "Uso: $0 [--bundle|--bundle-only]" >&2; exit 2 ;;
esac
for cmd in cargo flatpak flatpak-builder; do
  command -v "$cmd" >/dev/null || { echo "Comando mancante: $cmd" >&2; exit 1; }
done
mkdir -p .cargo
config="$(mktemp)"
trap 'rm -f "$config"' EXIT
cargo vendor --locked vendor > "$config"
if [ -e .cargo/config.toml ] && ! cmp -s .cargo/config.toml "$config"; then
  echo "Esiste una configurazione Cargo non generata: integra manualmente $config." >&2
  trap - EXIT
  exit 1
fi
cp "$config" .cargo/config.toml
id=io.github.bigimattia.RestaSveglio
bundle="${1:-}"
set -- --user --install-deps-from=flathub --default-branch=stable --force-clean
if [ "$bundle" != --bundle-only ]; then
  set -- "$@" --install
fi
if [ -n "$bundle" ]; then
  set -- "$@" --repo=flatpak-repo
fi
flatpak-builder "$@" build-flatpak "$id.yml"
if [ -n "$bundle" ]; then
  flatpak build-bundle flatpak-repo bancha.flatpak "$id" stable \
    --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo
fi
