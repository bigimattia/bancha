#!/bin/sh
set -eu
cd "$(dirname "$0")"

case "$#:${1:-}" in
  0:) bundle= ;;
  1:--bundle|1:--bundle-only) bundle=$1 ;;
  *) echo "Uso: $0 [--bundle|--bundle-only]" >&2; exit 2 ;;
esac
for cmd in cargo flatpak flatpak-builder; do
  command -v "$cmd" >/dev/null || { echo "Comando mancante: $cmd" >&2; exit 1; }
done

id=io.github.bigimattia.Bancha
cache=.bancha-build-cache
if ! mkdir "$cache"; then
  echo "Rimuovi $cache se una build precedente è stata interrotta." >&2
  exit 1
fi
trap 'rm -rf "$cache"' EXIT
vendor() {
  name=$1
  shift
  echo "Vendoring $name"
  cargo vendor --locked "$@" "$cache/$name" > "$cache/$name.toml"
  # Keep the vendor trees separate: some crate versions are from different sources.
  sed -i "s|^directory = .*|directory = \"/run/build/bancha/$cache/$name\"|" "$cache/$name.toml"
}
vendor standard
vendor cosmic --manifest-path cosmic/Cargo.toml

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
