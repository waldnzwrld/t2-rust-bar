//! Touch Bar for T2 MacBooks running sway on Linux.
//!
//! Event-driven: the main thread sleeps on a channel fed by the source threads (touch, sway,
//! media, notifications, key helper, file watcher, idle) and only wakes on a timer for an
//! animation frame or a widget's own deadline while the bar is lit.

mod app;
mod backlight;
mod bus;
mod capture;
mod config;
mod display;
mod flexcli;
mod fx;
mod gfx;
mod keys;
mod sources;
mod widget;
mod widgets;

use config::Config;
use sources::{Event, KeyMsg};
use std::collections::HashMap;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};
use widget::{Cmd, Cx};

const FRAME: Duration = Duration::from_millis(16);

struct Services {
    sway: sources::sway::Sway,
    keyd: sources::keyd::Keyd,
    mpris: sources::mpris::Mpris,
    notify: sources::notify::Notify,
}

/// Last state from each source, replayed into freshly built widgets after a config reload.
#[derive(Default)]
struct Replay {
    desktops: Option<Event>,
    media: Option<Event>,
    flex: HashMap<String, Event>,
    notes: Vec<(u32, Event)>,
}

impl Replay {
    fn record(&mut self, ev: &Event) {
        match ev {
            Event::Desktops { .. } => self.desktops = Some(ev.clone()),
            Event::Media(_) => self.media = Some(ev.clone()),
            Event::FlexSet(i) => { self.flex.insert(i.name.clone(), ev.clone()); }
            Event::FlexRemove(n) => { self.flex.remove(n); }
            Event::NotifyShow(n) => {
                self.notes.retain(|(id, _)| *id != n.id);
                self.notes.push((n.id, ev.clone()));
            }
            Event::NotifyClose(id) => self.notes.retain(|(i, _)| i != id),
            _ => {}
        }
    }
    fn events(&self) -> Vec<Event> {
        self.desktops.iter().chain(&self.media).chain(self.flex.values()).chain(self.notes.iter().map(|n| &n.1))
            .cloned().collect()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("flex") => std::process::exit(flexcli::run(&args[2..])),
        Some(c @ ("screenshot" | "record")) => std::process::exit(capture::run(c, &args[2..])),
        Some("-h" | "--help") => {
            println!("rust-bar                 run the bar (normally started by its systemd user service)\n\
                      rust-bar flex ...        put text, progress or images in the flex zone (--help for more)\n\
                      rust-bar screenshot      save what the bar shows as a PNG\n\
                      rust-bar record SECONDS  record the bar to a GIF");
            return;
        }
        Some("-V" | "--version") => { println!("rust-bar {}", env!("CARGO_PKG_VERSION")); return; }
        Some(other) => { eprintln!("rust-bar: unknown command {other:?} (try --help)"); std::process::exit(2); }
        None => {}
    }

    let (tx, rx) = mpsc::channel();
    // Claim notifications first, so the notification daemon (e.g. mako) queues behind us.
    let notify = sources::notify::spawn(tx.clone());
    sd_notify_ready();

    let mut cfg = Config::load().unwrap_or_else(|e| {
        eprintln!("rust-bar: config error, using defaults: {e}");
        Config::parse(config::DEFAULT).unwrap()
    });
    let mut disp = display::Display::open(cfg.bar.flip).unwrap_or_else(|e| fail("opening the Touch Bar display", e));
    sources::touch::spawn(tx.clone(), disp.length).unwrap_or_else(|e| fail("opening the Touch Bar touch input", e));
    let svc = Services {
        sway: sources::sway::Sway::spawn(tx.clone()),
        keyd: sources::keyd::Keyd::spawn(tx.clone()),
        mpris: sources::mpris::Mpris::spawn(tx.clone()),
        notify,
    };
    if let Err(e) = sources::watch::spawn(tx.clone()) {
        eprintln!("rust-bar: file watching unavailable: {e}");
    }
    let (dim_after, off_after) = (Duration::from_secs(cfg.bar.dim_after), Duration::from_secs(cfg.bar.off_after));
    let idle_ok = match sources::idle::spawn(tx.clone(), &[dim_after.as_millis() as u32, off_after.as_millis() as u32]) {
        Ok(()) => true,
        Err(e) => { eprintln!("rust-bar: no idle notifications ({e}); dimming on touch inactivity only"); false }
    };
    drop(tx);

    let mut app = app::App::build(&cfg, disp.length).unwrap_or_else(|e| fail("config", e));
    write_flex_size(&app);
    let mut backlight = backlight::Backlight::new();
    let mut replay = Replay::default();

    let mut last_touch = Instant::now();
    let mut user_idle = [false, false];
    let (mut touching, mut wake_touch) = (false, false);
    let mut fn_down = false;
    let (mut meta_since, mut meta_other, mut meta_shown) = (None::<Instant>, false, false);
    let mut prev_brightness = 2;
    let mut recorder: Option<capture::Recorder> = None;

    loop {
        let now = Instant::now();

        // Brightness: lit by touches, or by the user being active (per the compositor).
        let since = now - last_touch;
        let touch_level = if since < dim_after { 2 } else if since < off_after { 1 } else { 0 };
        let user_level = if !idle_ok || user_idle[1] { 0 } else if user_idle[0] { 1 } else { 2 };
        let brightness = touch_level.max(user_level);
        backlight.set(brightness);
        if brightness > 0 && prev_brightness == 0 {
            app.invalidate();
        }
        prev_brightness = brightness;

        // Which layer: Fn held -> "fn"; Cmd held a moment with no other key -> "meta".
        let meta_due = meta_since.filter(|_| !meta_other && !meta_shown).map(|t| t + Duration::from_millis(cfg.bar.meta_hold_ms));
        if meta_due.is_some_and(|d| now >= d) {
            meta_shown = true;
            last_touch = now;
        }
        let mut cx = Cx { now, lit: brightness > 0, cmds: vec![] };
        app.set_layer(if fn_down { "fn" } else if meta_shown { "meta" } else { "main" }, &mut cx);

        if brightness > 0 {
            if app.deadline().is_some_and(|d| d <= now) {
                app.tick(&mut cx);
            }
            let presented = app.render(&mut disp, now);
            if let Some(r) = &mut recorder {
                if !r.frame(&app.gfx.pix, presented, now) { recorder = None; }
            }
        }
        run(cx.cmds, &svc, &mut last_touch, &mut replay);

        // Sleep until the next event or timer.
        let deadline = [
            (brightness > 0 && app.animating()).then(|| now + FRAME),
            if brightness > 0 { app.deadline() } else { None },
            match touch_level { 2 => Some(last_touch + dim_after), 1 => Some(last_touch + off_after), _ => None },
            meta_due,
            recorder.as_ref().and_then(|r| r.deadline()),
        ].into_iter().flatten().min();
        let ev = match deadline {
            Some(d) => match rx.recv_timeout(d.saturating_duration_since(Instant::now())) {
                Ok(ev) => ev,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() { Ok(ev) => ev, Err(_) => return },
        };

        let mut cx = Cx { now: Instant::now(), lit: brightness > 0, cmds: vec![] };
        match ev {
            Event::Touch { down, x } => {
                if down && !touching && brightness < 2 {
                    wake_touch = true; // first touch on a dim bar only wakes it
                }
                touching = down;
                if !wake_touch {
                    app.touch(down, x as f32, &mut cx);
                }
                if !down { wake_touch = false; }
                last_touch = cx.now;
            }
            Event::Key(KeyMsg::Fn(d)) => fn_down = d,
            Event::Key(KeyMsg::Meta(true)) => (meta_since, meta_other, meta_shown) = (Some(cx.now), false, false),
            Event::Key(KeyMsg::Meta(false)) => (meta_since, meta_shown) = (None, false),
            Event::Key(KeyMsg::Other) => (meta_other, meta_shown) = (true, false),
            Event::Idle { which, idle } => if let Some(s) = user_idle.get_mut(which) { *s = idle },
            Event::CaptureRequest => if let Some(req) = capture::take_request() {
                recorder = Some(capture::Recorder::new(req, cx.now));
                app.invalidate(); // start from a complete frame
                cx.cmds.push(Cmd::Wake);
            },
            Event::ConfigChanged => match config::Config::load().and_then(|c| app::App::build(&c, disp.length).map(|a| (c, a))) {
                Ok((c, a)) => {
                    eprintln!("rust-bar: config reloaded");
                    (cfg, app) = (c, a);
                    for e in replay.events() { app.event(&e, &mut cx); }
                    cx.cmds.retain(|c| !matches!(c, Cmd::Wake));
                    write_flex_size(&app);
                }
                Err(e) => eprintln!("rust-bar: config not applied: {e}"),
            },
            ev => {
                replay.record(&ev);
                app.event(&ev, &mut cx);
            }
        }
        run(cx.cmds, &svc, &mut last_touch, &mut replay);
    }
}

fn run(cmds: Vec<Cmd>, svc: &Services, last_touch: &mut Instant, replay: &mut Replay) {
    for cmd in cmds {
        match cmd {
            Cmd::SwitchDesktop(id) => svc.sway.switch_to(&id),
            Cmd::Key { code, down } => svc.keyd.key(code, down),
            Cmd::Media(m) => svc.mpris.call(m),
            Cmd::NotifyInvoke { id, action } => svc.notify.invoke(id, &action),
            Cmd::NotifyClosed { id, reason } => {
                svc.notify.closed(id, reason);
                replay.notes.retain(|(i, _)| *i != id);
            }
            Cmd::Run(c) => spawn(&c),
            Cmd::Sway(c) => svc.sway.command(&c),
            Cmd::Wake => *last_touch = Instant::now(),
        }
    }
}

/// Run a shell command fully detached from the bar.
fn spawn(cmd: &str) {
    match Command::new("sh").arg("-c").arg(cmd).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .process_group(0).spawn()
    {
        Ok(mut child) => { std::thread::spawn(move || child.wait()); }
        Err(e) => eprintln!("rust-bar: running {cmd:?}: {e}"),
    }
}

/// Tell flex-zone writers how big their images should be.
fn write_flex_size(app: &app::App) {
    let path = sources::watch::runtime_dir().join("flex-size");
    match app.rect_of("flex") {
        Some(r) => { let _ = std::fs::write(path, format!("{}x{}\n", r.w as u32, gfx::H as u32)); }
        None => { let _ = std::fs::remove_file(path); }
    }
}

/// Tell systemd (Type=notify) we're started, i.e. we've made our notification-name request.
fn sd_notify_ready() {
    if let Ok(path) = std::env::var("NOTIFY_SOCKET") {
        let sock = std::os::unix::net::UnixDatagram::unbound();
        let _ = sock.and_then(|s| {
            if let Some(abs) = path.strip_prefix('@') {
                use std::os::linux::net::SocketAddrExt;
                let addr = std::os::unix::net::SocketAddr::from_abstract_name(abs.as_bytes())?;
                s.send_to_addr(b"READY=1", &addr)
            } else {
                s.send_to(b"READY=1", &path)
            }
        });
    }
}

fn fail(what: &str, e: impl std::fmt::Display) -> ! {
    eprintln!("rust-bar: {what}: {e}");
    std::process::exit(1);
}
