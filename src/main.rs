//! awake - keep the PC awake for a while (like PowerToys Awake), for Linux desktops.
//!
//!   awake --tray            system tray app
//!   awake                   stay awake until Ctrl+C
//!   awake 90m | 1h30m | 2h  stay awake for a duration (a bare number = minutes)
//!   awake 17:30             stay awake until a clock time
//!   awake 1h --screen-off   keep the PC awake but let the screen dim, lock and turn off

use chrono::{DateTime, Duration, Local, NaiveTime};
use ksni::blocking::TrayMethods;
use ksni::menu::{CheckmarkItem, RadioGroup, RadioItem, StandardItem};
use ksni::{MenuItem, ToolTip};
use std::collections::HashMap;
use std::process::{Command, exit};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::{env, fs, io, path::PathBuf, thread};
use zbus::blocking::Connection;
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::zvariant::{OwnedFd, OwnedObjectPath, Value};

const APP: &str = "awake";
const BUS_NAME: &str = "io.github.oabdallat.awake";
// "-symbolic" + fill-only paths: GNOME/COSMIC recolour these, Plasma uses the embedded colour scheme.
const ICON_ON: &str = "awake-on-symbolic";
const ICON_OFF: &str = "awake-off-symbolic";
/// (path under the hicolor theme, contents) — embedded so the binary is self-contained.
const ICONS: [(&str, &str); 3] = [
    ("scalable/status/awake-on-symbolic.svg", include_str!("../assets/icons/awake-on-symbolic.svg")),
    ("scalable/status/awake-off-symbolic.svg", include_str!("../assets/icons/awake-off-symbolic.svg")),
    ("scalable/apps/awake.svg", include_str!("../assets/icons/awake.svg")),
];
const DESKTOP_ENTRY: &str = include_str!("../packaging/awake.desktop");
const USAGE: &str = "usage: awake [WHEN] [-s|--screen-off] | awake --tray

  WHEN   90m, 1h30m, 2h, 45 (minutes) or a clock time like 17:30.
         Omit it to stay awake until Ctrl+C.
  -s     let the screen dim, lock and turn off as usual
         (by default the screen stays on too)
  -t     run the system tray app";

type Deadline = Option<DateTime<Local>>; // None = indefinitely

// ---------- time parsing ----------

fn parse_deadline(text: &str) -> Result<Deadline, String> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return Ok(None);
    }
    let now = Local::now();
    let bad = || format!("can't understand {text:?} (try 90m, 1h30m or 17:30)");
    if t.contains(':') {
        let clock = NaiveTime::parse_from_str(&t, "%H:%M").map_err(|_| bad())?;
        let mut at = now.with_time(clock).single().ok_or_else(bad)?;
        if at <= now {
            at += Duration::days(1);
        }
        return Ok(Some(at));
    }
    if let Ok(mins) = t.parse::<i64>() {
        return Ok(Some(now + Duration::minutes(mins)));
    }
    // "1h30m", "45s", "2h 15m"
    let (mut total, mut num) = (Duration::zero(), String::new());
    for c in t.chars().filter(|c| !c.is_whitespace()) {
        match c {
            '0'..='9' => num.push(c),
            'h' | 'm' | 's' if !num.is_empty() => {
                let n: i64 = num.parse().map_err(|_| bad())?;
                total += match c { 'h' => Duration::hours(n), 'm' => Duration::minutes(n), _ => Duration::seconds(n) };
                num.clear();
            }
            _ => return Err(bad()),
        }
    }
    if !num.is_empty() || total.is_zero() {
        return Err(bad());
    }
    Ok(Some(now + total))
}

fn fmt_left(deadline: DateTime<Local>) -> String {
    let secs = (deadline - Local::now()).num_seconds().max(0);
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    if h > 0 { format!("{h}h {m:02}m") } else { format!("{m}m {s:02}s") }
}

fn describe(deadline: Deadline) -> String {
    match deadline {
        Some(d) => format!("until {}", d.format("%H:%M")),
        None => "indefinitely".into(),
    }
}

// ---------- inhibiting ----------

/// Holds the sleep (and optionally screen) inhibitions. Every backend drops them when our D-Bus
/// connection closes (or the logind fd), so they also go away if the process crashes or is killed.
/// Tried in order: the freedesktop APIs (Plasma, Xfce, …), the desktop portal (GNOME, COSMIC, …), logind.
struct Inhibitor {
    bus: Connection,
    cookies: Vec<(Api, u32)>,
    portal: Option<OwnedObjectPath>, // Request handle; closing it ends the inhibition
    logind_fd: Option<OwnedFd>,      // last resort: held while open
}

type Api = (&'static str, &'static str, &'static str); // (service, path, interface)
const POWER: Api = (
    "org.freedesktop.PowerManagement",
    "/org/freedesktop/PowerManagement/Inhibit",
    "org.freedesktop.PowerManagement.Inhibit",
);
const SCREEN: Api =
    ("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver");
const PORTAL: &str = "org.freedesktop.portal.Desktop";

impl Inhibitor {
    fn new(bus: Connection) -> Self {
        Self { bus, cookies: vec![], portal: None, logind_fd: None }
    }

    fn inhibit(&mut self, api: Api, why: &str) -> bool {
        let (svc, path, iface) = api;
        let reply = self.bus.call_method(Some(svc), path, Some(iface), "Inhibit", &(APP, why));
        match reply.and_then(|m| m.body().deserialize::<u32>()) {
            Ok(cookie) => {
                self.cookies.push((api, cookie));
                true
            }
            Err(_) => false,
        }
    }

    fn acquire(&mut self, display: bool, why: &str) {
        self.release();
        // AWAKE_BACKEND=portal|logind skips the earlier backends (for testing them on Plasma).
        let skip = env::var("AWAKE_BACKEND").unwrap_or_default();
        if skip.is_empty() {
            if self.inhibit(POWER, why) && (!display || self.inhibit(SCREEN, why)) {
                return;
            }
            self.release(); // drop a half-done attempt
        }
        if skip != "logind" {
            let flags: u32 = if display { 4 | 8 } else { 4 }; // suspend | idle
            let options = HashMap::from([("reason", Value::from(why))]);
            let reply = self.bus.call_method(Some(PORTAL), "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.Inhibit"), "Inhibit", &("", flags, options));
            if let Ok(handle) = reply.and_then(|m| m.body().deserialize::<OwnedObjectPath>()) {
                self.portal = Some(handle);
                return;
            }
        }
        let what = if display { "idle:sleep" } else { "sleep" };
        self.logind_fd = Connection::system()
            .and_then(|sys| {
                let m = sys.call_method(
                    Some("org.freedesktop.login1"),
                    "/org/freedesktop/login1",
                    Some("org.freedesktop.login1.Manager"),
                    "Inhibit",
                    &(what, APP, why, "block"),
                )?;
                m.body().deserialize::<OwnedFd>()
            })
            .inspect_err(|e| eprintln!("awake: could not inhibit sleep: {e}"))
            .ok();
    }

    fn release(&mut self) {
        for ((svc, path, iface), cookie) in self.cookies.drain(..) {
            let _ = self.bus.call_method(Some(svc), path, Some(iface), "UnInhibit", &(cookie,));
        }
        if let Some(handle) = self.portal.take() {
            let _ = self.bus.call_method(Some(PORTAL), &handle, Some("org.freedesktop.portal.Request"), "Close", &());
        }
        self.logind_fd = None;
    }

    fn active(&self) -> bool {
        !self.cookies.is_empty() || self.portal.is_some() || self.logind_fd.is_some()
    }
}

fn notify(bus: &Connection, body: &str) {
    let hints: HashMap<&str, Value> = HashMap::new();
    let _ = bus.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(APP, 0u32, APP, "Awake", body, Vec::<&str>::new(), hints, 5000i32),
    );
}

// ---------- CLI ----------

fn run_cli(deadline: Deadline, display: bool) {
    let bus = Connection::session().unwrap_or_else(|e| {
        eprintln!("awake: no D-Bus session: {e}");
        exit(1)
    });
    let mut inh = Inhibitor::new(bus);
    inh.acquire(display, &format!("Requested from the command line ({})", describe(deadline)));
    println!("Awake {}{}. Ctrl+C to stop.", describe(deadline), if display { " with screen on" } else { " (screen may turn off)" });

    let (tx, rx) = mpsc::channel();
    ctrlc::set_handler(move || {
        let _ = tx.send(());
    })
    .expect("signal handler");
    // Check the wall clock every second instead of sleeping until the deadline: the sleep timer
    // pauses while the machine is suspended, which would keep us awake past the deadline.
    while !deadline.is_some_and(|d| Local::now() >= d) {
        if !matches!(rx.recv_timeout(std::time::Duration::from_secs(1)), Err(RecvTimeoutError::Timeout)) {
            break; // Ctrl+C / SIGTERM
        }
    }
    inh.release();
    println!("Awake off.");
}

// ---------- tray ----------

const MODES: [(&str, &str); 8] = [
    ("Off", "off"),
    ("Indefinitely", ""),
    ("30 minutes", "30m"),
    ("1 hour", "1h"),
    ("2 hours", "2h"),
    ("4 hours", "4h"),
    ("8 hours", "8h"),
    ("Custom…", "custom"),
];
const OFF: usize = 0;
const INDEFINITE: usize = 1;
const CUSTOM: usize = 7;

enum Cmd {
    Custom(Result<Deadline, String>),
    Quit,
}

struct AwakeTray {
    inh: Inhibitor,
    deadline: Deadline,
    selected: usize,
    display: bool,
    icons: PathBuf,
    tx: Sender<Cmd>,
}

fn xdg_dir(var: &str, fallback: &str) -> PathBuf {
    env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(fallback))
}

fn settings_path() -> PathBuf {
    xdg_dir("XDG_CONFIG_HOME", ".config").join(APP).join("settings")
}

fn autostart_path() -> PathBuf {
    xdg_dir("XDG_CONFIG_HOME", ".config").join("autostart").join("awake.desktop")
}

/// Turns "start at login" on (writes an autostart entry that runs this binary) or off.
fn set_autostart(on: bool) -> io::Result<()> {
    let path = autostart_path();
    if !on {
        return fs::remove_file(path);
    }
    let exe = env::current_exe()?;
    let entry = DESKTOP_ENTRY.replace("Exec=awake", &format!("Exec={}", exe.display()));
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, entry)
}

/// The icon dir holding our icons: a package's (e.g. /usr/share/icons) if installed, otherwise
/// the user's ~/.local/share/icons, where the embedded icons are written if missing or outdated.
fn icons_dir() -> PathBuf {
    let system = env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let packaged = system.split(':').map(|d| PathBuf::from(d).join("icons")).find(|d| {
        d.join("hicolor/scalable/status").join(format!("{ICON_ON}.svg")).exists()
    });
    if let Some(dir) = packaged {
        return dir;
    }
    let user = xdg_dir("XDG_DATA_HOME", ".local/share").join("icons");
    for (rel, svg) in ICONS {
        let path = user.join("hicolor").join(rel);
        if fs::read_to_string(&path).is_ok_and(|cur| cur == svg) {
            continue;
        }
        let _ = fs::create_dir_all(path.parent().unwrap());
        if let Err(e) = fs::write(&path, svg) {
            eprintln!("awake: can't install icon {}: {e}", path.display());
        }
    }
    user
}

/// Asks for a custom time with kdialog (Plasma) or zenity (GNOME and others).
/// Ok(None) = cancelled; Err = neither tool is installed.
fn ask_custom() -> Result<Option<String>, ()> {
    const PROMPT: &str = "Stay awake for (90m, 1h30m) or until (17:30):";
    let dialogs = [
        ("kdialog", vec!["--title", "Awake", "--inputbox", PROMPT]),
        ("zenity", vec!["--entry", "--title=Awake", "--text", PROMPT]),
    ];
    for (tool, args) in dialogs {
        if let Ok(out) = Command::new(tool).args(args).output() {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Ok(Some(text).filter(|t| out.status.success() && !t.is_empty()));
        }
    }
    Err(())
}

impl AwakeTray {
    fn turn_on(&mut self, deadline: Deadline, selected: usize) {
        self.deadline = deadline;
        self.selected = selected;
        self.inh.acquire(self.display, &format!("Staying awake {}", describe(deadline)));
    }

    fn turn_off(&mut self) {
        self.inh.release();
        self.deadline = None;
        self.selected = OFF;
    }

    fn tick(&mut self) {
        if self.deadline.is_some_and(|d| Local::now() >= d) {
            self.turn_off();
            notify(&self.inh.bus, "Time's up — normal power settings are back.");
        }
    }

    fn status(&self) -> String {
        match (self.inh.active(), self.deadline) {
            (false, _) => "Off".into(),
            (true, Some(d)) => format!("On — {} left (until {})", fmt_left(d), d.format("%H:%M")),
            (true, None) => "On — indefinitely".into(),
        }
    }

    fn select(&mut self, i: usize) {
        match i {
            OFF => self.turn_off(),
            CUSTOM => {
                // The dialog blocks, so ask on another thread; the main loop applies the answer.
                let tx = self.tx.clone();
                thread::spawn(move || match ask_custom() {
                    Ok(Some(text)) => drop(tx.send(Cmd::Custom(parse_deadline(&text)))),
                    Ok(None) => {}
                    Err(()) => drop(tx.send(Cmd::Custom(Err(
                        "Custom times need kdialog or zenity installed. Or use the command line: awake 90m".into(),
                    )))),
                });
            }
            _ => {
                let deadline = parse_deadline(MODES[i].1).expect("preset durations parse");
                self.turn_on(deadline, i);
            }
        }
    }
}

impl ksni::Tray for AwakeTray {
    fn id(&self) -> String {
        APP.into()
    }
    fn title(&self) -> String {
        "Awake".into()
    }
    fn icon_theme_path(&self) -> String {
        self.icons.to_string_lossy().into() // lets the panel find our icons without a cache refresh
    }
    fn icon_name(&self) -> String {
        if self.inh.active() { ICON_ON } else { ICON_OFF }.into()
    }
    fn tool_tip(&self) -> ToolTip {
        ToolTip { title: "Awake".into(), description: self.status(), ..Default::default() }
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        // left click: toggle indefinite on/off
        if self.inh.active() { self.turn_off() } else { self.turn_on(None, INDEFINITE) }
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem { label: self.status(), enabled: false, ..Default::default() }.into(),
            MenuItem::Separator,
            RadioGroup {
                selected: self.selected,
                select: Box::new(|t: &mut Self, i| t.select(i)),
                options: MODES.iter().map(|(label, _)| RadioItem { label: (*label).into(), ..Default::default() }).collect(),
            }
            .into(),
            MenuItem::Separator,
            CheckmarkItem {
                label: "Keep screen on".into(),
                checked: self.display,
                activate: Box::new(|t: &mut Self| {
                    t.display = !t.display;
                    let path = settings_path();
                    let _ = fs::create_dir_all(path.parent().unwrap());
                    let _ = fs::write(&path, format!("display={}\n", t.display));
                    if t.inh.active() {
                        t.turn_on(t.deadline, t.selected); // re-acquire with the new screen setting
                    }
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Start at login".into(),
                checked: autostart_path().exists(),
                activate: Box::new(|t: &mut Self| {
                    if let Err(e) = set_autostart(!autostart_path().exists()) {
                        notify(&t.inh.bus, &format!("Couldn't change start at login: {e}"));
                    }
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|t: &mut Self| {
                    let _ = t.tx.send(Cmd::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

fn run_tray() {
    let bus = Connection::session().unwrap_or_else(|e| {
        eprintln!("awake: no D-Bus session: {e}");
        exit(1)
    });
    match bus.request_name_with_flags(BUS_NAME, RequestNameFlags::DoNotQueue.into()) {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {}
        _ => {
            eprintln!("awake tray is already running.");
            exit(0)
        }
    }

    // Screen stays on unless the user unticked it: a dark, locked screen looks like sleep.
    let display = !fs::read_to_string(settings_path()).is_ok_and(|s| s.contains("display=false"));
    let (tx, rx) = mpsc::channel();
    let sig_tx = tx.clone();
    ctrlc::set_handler(move || {
        let _ = sig_tx.send(Cmd::Quit);
    })
    .expect("signal handler");

    let tray = AwakeTray { inh: Inhibitor::new(bus), deadline: None, selected: OFF, display, icons: icons_dir(), tx };
    // assume_sni_available: at login we may start before the panel is up
    let handle = tray.assume_sni_available(true).spawn().unwrap_or_else(|e| {
        eprintln!("awake: can't show tray icon: {e}");
        exit(1)
    });

    loop {
        match rx.recv_timeout(std::time::Duration::from_secs(1)) {
            Ok(Cmd::Custom(Ok(deadline))) => {
                handle.update(|t| t.turn_on(deadline, CUSTOM));
            }
            Ok(Cmd::Custom(Err(msg))) => {
                handle.update(|t| notify(&t.inh.bus, &msg));
            }
            Ok(Cmd::Quit) => break,
            Err(RecvTimeoutError::Timeout) => {
                // only touch the tray while a timer runs, so it's fully idle when off
                handle.update(|t| if t.inh.active() { t.tick() });
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    handle.update(|t| t.inh.release());
    handle.shutdown().wait();
}

// ---------- main ----------

fn main() {
    let (mut when, mut display, mut tray) = (String::new(), true, false);
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "-s" | "--screen-off" => display = false,
            "-t" | "--tray" => tray = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            a if a.starts_with('-') || !when.is_empty() => {
                eprintln!("awake: unexpected argument {a:?}\n\n{USAGE}");
                exit(2)
            }
            a => when = a.into(),
        }
    }
    if tray {
        return run_tray();
    }
    match parse_deadline(&when) {
        Ok(deadline) => run_cli(deadline, display),
        Err(e) => {
            eprintln!("awake: {e}");
            exit(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mins(s: &str) -> i64 {
        (parse_deadline(s).unwrap().unwrap() - Local::now()).num_seconds().div_euclid(60) + 1
    }

    #[test]
    fn durations() {
        assert_eq!(parse_deadline("").unwrap(), None);
        assert_eq!(mins("90m"), 90);
        assert_eq!(mins("1h30m"), 90);
        assert_eq!(mins("1h 30m"), 90);
        assert_eq!(mins("45"), 45);
        assert_eq!(mins("2h"), 120);
    }

    #[test]
    fn clock_time_is_in_the_future() {
        let d = parse_deadline("00:00").unwrap().unwrap();
        assert!(d > Local::now() && d - Local::now() <= Duration::days(1));
        assert_eq!(d.format("%H:%M").to_string(), "00:00");
    }

    #[test]
    fn rejects_garbage() {
        for bad in ["abc", "5x", "1h foo", "m", "25:99", "10h5"] {
            assert!(parse_deadline(bad).is_err(), "{bad} should fail");
        }
    }
}
