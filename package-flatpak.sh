#!/bin/sh
set -eu
cd "$(dirname "$0")"

bundle=
suffix=
for arg; do
  case "$arg" in
    --bundle|--bundle-only) [ -z "$bundle" ] || exit 2; bundle="$arg" ;;
    --cosmic|--gnome|--kde)
      [ -z "$suffix" ] || { echo "Scegli una sola edizione." >&2; exit 2; }
      suffix="-${arg#--}" ;;
    *) echo "Uso: $0 [--bundle|--bundle-only] [--cosmic|--gnome|--kde]" >&2; exit 2 ;;
  esac
done
for cmd in cargo flatpak flatpak-builder; do
  command -v "$cmd" >/dev/null || { echo "Comando mancante: $cmd" >&2; exit 1; }
done

id=io.github.bigimattia.Bancha
manifest="$id.yml"
# Keep the two vendored trees separate: Tauri and COSMIC can resolve
# equal crate versions from different sources (such as COSMIC's winit fork).
cache=.bancha-build-cache
if ! mkdir "$cache"; then
  echo "Rimuovi $cache se una build precedente è stata interrotta." >&2
  exit 1
fi
trap 'rm -rf "$cache"' EXIT
vendor() {
  variant="$1"
  shift
  cargo vendor --locked "$@" "$cache/$variant" > "$cache/$variant.toml"
  # This is the location assigned by Flatpak Builder to the bancha module.
  sed -i "s|^directory = .*|directory = \"/run/build/bancha/$cache/$variant\"|" "$cache/$variant.toml"
}
vendor standard
case "$suffix" in
  -cosmic) manifest="$id.COSMIC.yml"; vendor cosmic --manifest-path cosmic/Cargo.toml ;;
  -gnome) manifest="$id.GNOME.yml" ;;
  -kde) manifest="$id.KDE.yml" ;;
esac

repo="flatpak-repo$suffix"
set -- --user --install-deps-from=flathub --default-branch=stable --force-clean
if [ "$bundle" != --bundle-only ]; then
  set -- "$@" --install
fi
if [ -n "$bundle" ]; then
  set -- "$@" "--repo=$repo"
fi
flatpak-builder "$@" "build-flatpak$suffix" "$manifest"
if [ -n "$bundle" ]; then
  flatpak build-bundle "$repo" "bancha$suffix.flatpak" "$id" stable \
    --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo
fi
