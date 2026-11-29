#!/usr/bin/env bash
# Builds and installs `awake` for the current user. Re-run to update; ./install.sh --uninstall removes it.
set -euo pipefail
cd "$(dirname "$0")"
bin=~/.local/bin/awake
app=~/.local/share/applications/awake.desktop
autostart=~/.config/autostart/awake.desktop
icons=~/.local/share/icons/hicolor/scalable

if [[ "${1:-}" == "--uninstall" ]]; then
  pkill -x awake || true
  rm -f "$bin" "$app" "$autostart" "$icons"/status/awake-{on,off}.svg "$icons"/apps/awake.svg
  rm -rf ~/.config/awake
  echo "Removed awake."; exit 0
fi

cargo build --release
pkill -x awake || true   # stop the old tray so the binary can be replaced
install -Dm755 target/release/awake "$bin"
install -Dm644 assets/icons/awake.svg "$icons/apps/awake.svg"   # the tray installs its own status icons too
install -Dm644 -t "$icons/status" assets/icons/awake-on.svg assets/icons/awake-off.svg

mkdir -p "$(dirname "$app")" "$(dirname "$autostart")"
cat > "$app" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Awake
Comment=Keep the PC awake for a while
Exec=$bin --tray
Icon=awake
Categories=Utility;
DESKTOP
cp "$app" "$autostart"

echo "Installed $bin. Try: awake --help   (tray starts at login; launching it now)"
setsid -f "$bin" --tray >/dev/null 2>&1
