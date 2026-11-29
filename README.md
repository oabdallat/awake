<p align="center"><img src="assets/icons/awake.svg" width="128" alt="awake logo"></p>

# awake

Keep your Linux PC from sleeping for a set time, from the system tray or the command line.
Inspired by Microsoft PowerToys Awake; not affiliated with Microsoft, KDE or GNOME.
Written in Rust: a 2 MB binary that uses about 4 MB of RAM, with no runtime dependencies.

## Install

**Fedora** (KDE, Workstation, COSMIC and other spins):
```bash
sudo dnf copr enable oabdallat/awake
sudo dnf install awake
```

**Ubuntu, Debian, Pop!_OS, Mint**: download the `.deb` from the
[latest release](https://github.com/oabdallat/awake/releases/latest), then
`sudo apt install ./awake_*_amd64.deb`.

**Any other distro**: download the `awake-*-x86_64-linux.tar.gz` from the same page, unpack it and
run `./install.sh` (installs to `~/.local`, no root needed).

**From source** (needs Rust):
```bash
./install.sh             # builds, installs to ~/.local/bin, adds the tray app to autostart
./install.sh --uninstall
```
Packages don't turn on autostart; tick **Start at login** in the tray menu.

## Desktop support

| Desktop | Status | Notes |
|---|---|---|
| KDE Plasma 6 | ✅ Tested | Everything works out of the box. |
| GNOME | Expected to work, not yet tested | The tray needs the [AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/) (Ubuntu ships it). Without it, use the CLI. |
| COSMIC | Expected to work, not yet tested | |
| Others (Xfce, Cinnamon, …) | Expected to work, not yet tested | |

If you try it on one of these, please open an issue with how it went.

## Tray (`awake --tray`)
Right-click: **Off · Indefinitely · 30m · 1h · 2h · 4h · 8h · Custom…**, **Keep screen on** (on by
default; untick it to let the screen dim, lock and turn off while the PC itself stays awake) and
**Start at login**.
Left-click toggles indefinite on/off. The tooltip shows the time left; a notification appears when it ends.
Custom asks with `kdialog` or `zenity` and accepts `90m`, `1h30m`, `45` (minutes) or a clock time like `17:30`.

## CLI
```bash
awake              # until Ctrl+C
awake 90m          # for 90 minutes
awake 17:30        # until 17:30
awake 2h -s        # 2 hours, but let the screen turn off
```

## How it works
It asks the desktop over D-Bus not to sleep and, with "keep screen on", not to dim or lock. It tries,
in order:
1. `org.freedesktop.PowerManagement.Inhibit` + `org.freedesktop.ScreenSaver` (KDE Plasma, Xfce, …)
2. the desktop portal, `org.freedesktop.portal.Inhibit` (GNOME, COSMIC, …)
3. a logind inhibitor

Every one of these is dropped as soon as the process exits, even on a crash, so it can never leave
the PC stuck awake. When the timer ends, your normal power settings apply again; awake never changes them.

- Plasma only applies an inhibition after it has existed for about 5 seconds.
- Check what's active on Plasma: `busctl --user call org.freedesktop.PowerManagement /org/freedesktop/PowerManagement/Inhibit org.freedesktop.PowerManagement.Inhibit HasInhibit`
- `AWAKE_BACKEND=portal` or `AWAKE_BACKEND=logind` skips the earlier methods (for testing).

## Icons
`assets/icons/`: `awake.svg` is the app icon, `awake-logo.svg` the one-colour mark, and
`awake-on-symbolic.svg` / `awake-off-symbolic.svg` are the tray icons. They use filled shapes only,
so Plasma, GNOME and COSMIC can all recolour them to match the panel.
`assets/social-preview.png` is the GitHub social preview (Settings → Social preview).
Colours: amber `#F2A33A`, espresso `#2B1D14`.

## Develop
`cargo test` runs the duration-parser tests. Everything is in `src/main.rs`.
Packaging and releases: see [packaging/README.md](packaging/README.md).

## License
MIT, see [LICENSE](LICENSE). This covers the code and the icons in `assets/`.
