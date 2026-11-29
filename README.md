<p align="center"><img src="assets/icons/awake.svg" width="128" alt="awake logo"></p>

# awake

Keep your KDE Plasma PC from sleeping for a set time, from the system tray or the command line.
Inspired by Microsoft PowerToys Awake; not affiliated with Microsoft or KDE.
Written in Rust: a 1.8 MB binary that uses about 4 MB of RAM, with no runtime dependencies.

```bash
./install.sh             # builds, installs to ~/.local/bin, adds the tray app to autostart
./install.sh --uninstall
```

## Tray (`awake --tray`)
Right-click: **Off · Indefinitely · 30m · 1h · 2h · 4h · 8h · Custom…** and **Keep screen on** (on by default;
untick it to let the screen dim, lock and turn off while the PC itself stays awake).
Left-click toggles indefinite on/off. The tooltip shows the time left; a notification appears when it ends.
Custom (a `kdialog` prompt) accepts `90m`, `1h30m`, `45` (minutes) or a clock time like `17:30`.

## CLI
```bash
awake              # until Ctrl+C
awake 90m          # for 90 minutes
awake 17:30        # until 17:30
awake 2h -s        # 2 hours, but let the screen turn off
```

## How it works
It asks Plasma over D-Bus not to sleep (`org.freedesktop.PowerManagement.Inhibit`) and, with
"keep screen on", not to dim or lock (`org.freedesktop.ScreenSaver`). Plasma drops the request as
soon as the process exits, even on a crash, so it can never leave the PC stuck awake.
Off Plasma it falls back to a logind inhibitor.

- Plasma only applies an inhibition after it has existed for about 5 seconds.
- Check what's active: `busctl --user call org.freedesktop.PowerManagement /org/freedesktop/PowerManagement/Inhibit org.freedesktop.PowerManagement.Inhibit HasInhibit`

## Icons
`assets/icons/`: `awake.svg` is the app icon, `awake-logo.svg` the one-colour mark, and
`awake-on.svg` / `awake-off.svg` are the tray icons, which follow the Plasma colour scheme.
`assets/social-preview.png` is the GitHub social preview (Settings → Social preview).
Colours: amber `#F2A33A`, espresso `#2B1D14`.

## Develop
`cargo test` runs the duration-parser tests. Everything is in `src/main.rs`.

## License
MIT, see [LICENSE](LICENSE). This covers the code and the icons in `assets/`.
