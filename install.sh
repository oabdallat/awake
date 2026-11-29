#!/usr/bin/env bash
# Installs `awake` for the current user: from a release tarball (prebuilt ./awake) or a source
# checkout (builds it). Re-run to update; ./install.sh --uninstall removes it.
set -euo pipefail
cd "$(dirname "$0")"
bin=~/.local/bin/awake
app=~/.local/share/applications/awake.desktop
autostart=~/.config/autostart/awake.desktop
icons=~/.local/share/icons/hicolor/scalable

if [[ "${1:-}" == "--uninstall" ]]; then
  pkill -x awake || true
  rm -f "$bin" "$app" "$autostart" "$icons"/apps/awake.svg \
    "$icons"/status/awake-{on,off}{,-symbolic}.svg   # (pre-0.2 names too)
  rm -rf ~/.config/awake
  echo "Removed awake."; exit 0
fi

if [[ -x ./awake ]]; then
  src=./awake
else
  cargo build --release
  src=target/release/awake
fi
pkill -x awake || true   # stop the old tray so the binary can be replaced
install -Dm755 "$src" "$bin"
install -Dm644 assets/icons/awake.svg "$icons/apps/awake.svg"   # the tray installs its own status icons too
install -Dm644 -t "$icons/status" assets/icons/awake-{on,off}-symbolic.svg
mkdir -p "$(dirname "$app")" "$(dirname "$autostart")"
sed "s|^Exec=awake|Exec=$bin|" packaging/awake.desktop > "$app"
cp "$app" "$autostart"

echo "Installed $bin. Try: awake --help   (tray starts at login; launching it now)"
setsid -f "$bin" --tray >/dev/null 2>&1
