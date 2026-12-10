//! A freedesktop notification server (org.freedesktop.Notifications), so notifications
//! show on the bar instead of as popups from mako or another daemon.
//!
//! Only one program can own the name: this must start before the other daemon, which then
//! waits in the D-Bus queue (mako is also D-Bus activatable, so it takes over if we exit).

use super::Event;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;
use tiny_skia::Pixmap;
use zbus::blocking::Connection;
use zbus::fdo::RequestNameFlags;
use zbus::zvariant::OwnedValue;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

#[derive(Clone)]
pub struct Notification {
    pub id: u32,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    /// (key, label) pairs; "default" is the click action.
    pub actions: Vec<(String, String)>,
    pub icon: Option<Arc<Pixmap>>,
    /// None = stays until dismissed.
    pub timeout: Option<Duration>,
}

struct Server {
    tx: Sender<Event>,
    next_id: AtomicU32,
    default_timeout: Option<Duration>,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    fn get_capabilities(&self) -> Vec<&str> {
        vec!["actions", "body", "icon-static", "persistence"]
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(&self, app_name: String, replaces_id: u32, app_icon: String, summary: String, body: String,
              actions: Vec<String>, hints: HashMap<String, OwnedValue>, expire_timeout: i32) -> u32 {
        let id = if replaces_id != 0 { replaces_id } else { self.next_id.fetch_add(1, Ordering::Relaxed) };
        let critical = hints.get("urgency").and_then(|v| u8::try_from(v.clone()).ok()) == Some(2);
        let timeout = match expire_timeout {
            _ if critical => None,
            0 => None,
            t if t > 0 => Some(Duration::from_millis(t as u64)),
            _ => self.default_timeout,
        };
        let n = Notification {
            id,
            app_name,
            summary: plain(&summary),
            body: plain(&body),
            actions: actions.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0].clone(), c[1].clone())).collect(),
            icon: icon_from_hints(&hints, &app_icon).map(Arc::new),
            timeout,
        };
        let _ = self.tx.send(Event::NotifyShow(n));
        id
    }

    fn close_notification(&self, id: u32) {
        let _ = self.tx.send(Event::NotifyClose(id));
    }

    fn get_server_information(&self) -> (&str, &str, &str, &str) {
        ("Rust Bar", "t2-rust-bar", env!("CARGO_PKG_VERSION"), "1.2")
    }
}

/// Handle used by the main loop to send the server's signals.
#[derive(Clone)]
pub struct Notify {
    conn: Option<Connection>,
}

impl Notify {
    /// Close reasons: 1 expired, 2 dismissed by the user, 3 closed by CloseNotification.
    pub fn closed(&self, id: u32, reason: u32) {
        self.emit("NotificationClosed", &(id, reason));
    }

    pub fn invoke(&self, id: u32, action: &str) {
        self.emit("ActionInvoked", &(id, action));
    }

    fn emit<B: serde::Serialize + zbus::zvariant::DynamicType>(&self, signal: &str, body: &B) {
        if let Some(c) = &self.conn {
            if let Err(e) = c.emit_signal(None::<&str>, PATH, NAME, signal, body) {
                eprintln!("rust-bar: notification signal {signal}: {e}");
            }
        }
    }
}

pub fn spawn(tx: Sender<Event>) -> Notify {
    let start = || -> zbus::Result<Connection> {
        let conn = crate::bus::session()?;
        conn.object_server().at(PATH, Server { tx: tx.clone(), next_id: AtomicU32::new(1), default_timeout: mako_timeout() })?;
        let reply = conn.request_name_with_flags(NAME, RequestNameFlags::ReplaceExisting.into())?;
        if reply != zbus::fdo::RequestNameReply::PrimaryOwner {
            eprintln!("rust-bar: another notification daemon (e.g. mako) owns {NAME}; queued until it exits \
                       (remove `exec mako` from your sway config)");
        }
        Ok(conn)
    };
    match start() {
        Ok(conn) => Notify { conn: Some(conn) },
        Err(e) => {
            eprintln!("rust-bar: notification server: {e}");
            Notify { conn: None }
        }
    }
}

/// mako's own popup time: its global `default-timeout` (ms, 0 = never expires), else 5 s.
fn mako_timeout() -> Option<Duration> {
    let dir = std::env::var("XDG_CONFIG_HOME").ok().filter(|d| !d.is_empty())
        .unwrap_or_else(|| format!("{}/.config", std::env::var("HOME").unwrap_or_default()));
    timeout_from(&std::fs::read_to_string(format!("{dir}/mako/config")).unwrap_or_default())
}

/// Only the global section counts: criteria sections like `[urgency=critical]` start at the first `[`.
fn timeout_from(rc: &str) -> Option<Duration> {
    let ms: u64 = rc.lines().map(str::trim).take_while(|l| !l.starts_with('['))
        .find_map(|l| l.strip_prefix("default-timeout=")).and_then(|v| v.trim().parse().ok()).unwrap_or(5000);
    (ms > 0).then(|| Duration::from_millis(ms))
}

/// Strip the small HTML subset notifications may use and decode entities.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            '\n' if !in_tag => out.push(' '),
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'")
        .replace("&#39;", "'").replace("&amp;", "&")
}

fn icon_from_hints(hints: &HashMap<String, OwnedValue>, app_icon: &str) -> Option<Pixmap> {
    for key in ["image-data", "image_data", "icon_data"] {
        if let Some(v) = hints.get(key) {
            type Raw = (i32, i32, i32, bool, i32, i32, Vec<u8>);
            if let Ok((w, h, stride, alpha, _bits, ch, data)) = Raw::try_from(v.clone()) {
                if let Some(p) = raw_image(w, h, stride, alpha, ch, &data) {
                    return Some(p);
                }
            }
        }
    }
    let path_hint = hints.get("image-path").or(hints.get("image_path"))
        .and_then(|v| String::try_from(v.clone()).ok());
    for name in path_hint.iter().map(String::as_str).chain(std::iter::once(app_icon)) {
        if let Some(p) = icon_file(name).and_then(|f| super::watch::load_image(&f, 96)) {
            return Some(p);
        }
    }
    None
}

fn raw_image(w: i32, h: i32, stride: i32, alpha: bool, ch: i32, data: &[u8]) -> Option<Pixmap> {
    let (w, h, stride, ch) = (w as usize, h as usize, stride as usize, ch as usize);
    if w == 0 || h == 0 || ch < 3 || data.len() < stride * (h - 1) + w * ch {
        return None;
    }
    let mut rgba = image::RgbaImage::new(w as u32, h as u32);
    for y in 0..h {
        for x in 0..w {
            let p = y * stride + x * ch;
            let a = if alpha && ch >= 4 { data[p + 3] } else { 255 };
            rgba.put_pixel(x as u32, y as u32, image::Rgba([data[p], data[p + 1], data[p + 2], a]));
        }
    }
    super::watch::to_pixmap(image::DynamicImage::ImageRgba8(rgba), 96)
}

/// An icon given as a path, file:// URL or (raster) theme name.
fn icon_file(name: &str) -> Option<std::path::PathBuf> {
    if name.is_empty() {
        return None;
    }
    let name = name.strip_prefix("file://").unwrap_or(name);
    if name.starts_with('/') {
        return Some(name.into());
    }
    let candidates = [
        format!("/usr/share/icons/hicolor/64x64/apps/{name}.png"),
        format!("/usr/share/icons/hicolor/48x48/apps/{name}.png"),
        format!("/usr/share/icons/hicolor/128x128/apps/{name}.png"),
        format!("/usr/share/pixmaps/{name}.png"),
    ];
    candidates.into_iter().map(std::path::PathBuf::from).find(|p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mako_default_timeout() {
        let s = |ms| Some(Duration::from_millis(ms));
        assert_eq!(timeout_from("width=360\ndefault-timeout=6000\n[urgency=critical]\ndefault-timeout=0\n"), s(6000));
        assert_eq!(timeout_from("# none\n[urgency=critical]\ndefault-timeout=0\n"), s(5000));
        assert_eq!(timeout_from("default-timeout=0\n"), None);
    }
}
