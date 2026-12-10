//! rust-bar-keyd: the small root helper for Rust Bar.
//!
//! * Reads the internal keyboard and the "kanata" virtual keyboard (a remapper that grabs the
//!   physical device silences it for other readers), but only ever reports Fn and Cmd (Meta) up/down, plus an
//!   anonymous "other" when some other key is pressed while Cmd is held. Never which key.
//! * Owns a virtual keyboard (uinput) and presses keys for the app, limited to the
//!   allowlist in keys.rs (F-keys, media, volume, brightness).
//! * Talks to exactly one user over /run/rust-bar/keyd.sock (checked with SO_PEERCRED).
//!
//! Protocol (lines): helper -> app: "fn 1", "fn 0", "meta 1", "meta 0", "other"
//!                   app -> helper: "key <code> <1|0>"

#[path = "../keys.rs"]
mod keys;

use std::ffi::CString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};

const SOCKET: &str = "/run/rust-bar/keyd.sock";
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;

fn ioc(dir: u64, ty: u8, nr: u64, size: u64) -> u64 {
    (dir << 30) | (size << 16) | ((ty as u64) << 8) | nr
}

fn uid_of(user: &str) -> io::Result<u32> {
    let c = CString::new(user).unwrap();
    let pw = unsafe { libc::getpwnam(c.as_ptr()) };
    if pw.is_null() {
        return Err(io::Error::other(format!("no such user {user}")));
    }
    Ok(unsafe { (*pw).pw_uid })
}

fn keyboards() -> Vec<String> {
    select_keyboards(&fs::read_to_string("/proc/bus/input/devices").unwrap_or_default())
}

/// Open every keyboard `keyboards()` lists that isn't open yet.
fn open_new(kbds: &mut Vec<(String, File)>) {
    for p in keyboards() {
        if !kbds.iter().any(|k| k.0 == p) {
            if let Ok(f) = File::open(&p) {
                kbds.push((p, f));
            }
        }
    }
}

/// inotify on /dev/input. The remapper's virtual keyboard can appear after we start (boot order,
/// kanata restarting after resume); until then we'd read only the physical one, which it grabs.
fn input_watch() -> io::Result<File> {
    let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let f = unsafe { File::from_raw_fd(fd) };
    if unsafe { libc::inotify_add_watch(fd, c"/dev/input".as_ptr(), libc::IN_CREATE) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(f)
}

fn select_keyboards(devices: &str) -> Vec<String> {
    devices.split("\n\n")
        .filter(|b| b.lines().find_map(|l| l.strip_prefix("N: Name=\""))
            .and_then(|n| n.trim_end().strip_suffix('"'))
            .is_some_and(|n| n.contains("Internal Keyboard") || n == "kanata"))
        .filter_map(|b| b.lines().find_map(|l| l.strip_prefix("H: Handlers=").filter(|h| h.contains("kbd")))
            .and_then(|h| h.split_whitespace().find(|w| w.starts_with("event")))
            .map(|e| format!("/dev/input/{e}")))
        .collect()
}

fn event(ty: u16, code: u16, value: i32) -> [u8; 24] {
    let mut e = [0u8; 24];
    e[16..18].copy_from_slice(&ty.to_ne_bytes());
    e[18..20].copy_from_slice(&code.to_ne_bytes());
    e[20..24].copy_from_slice(&value.to_ne_bytes());
    e
}

fn make_uinput() -> io::Result<File> {
    let f = fs::OpenOptions::new().write(true).open("/dev/uinput")?;
    let fd = f.as_raw_fd();
    unsafe {
        if libc::ioctl(fd, ioc(1, b'U', 100, 4) as _, EV_KEY as libc::c_int) < 0 {
            return Err(io::Error::last_os_error());
        }
        for &(_, code) in keys::KEYS {
            libc::ioctl(fd, ioc(1, b'U', 101, 4) as _, code as libc::c_int);
        }
        #[repr(C)]
        struct Setup { bustype: u16, vendor: u16, product: u16, version: u16, name: [u8; 80], ff: u32 }
        let mut s = Setup { bustype: 0x06, vendor: 0, product: 0, version: 1, name: [0; 80], ff: 0 };
        let n = b"Touch Bar virtual keys";
        s.name[..n.len()].copy_from_slice(n);
        if libc::ioctl(fd, ioc(1, b'U', 3, std::mem::size_of::<Setup>() as u64) as _, &s) < 0
            || libc::ioctl(fd, ioc(0, b'U', 1, 0) as _) < 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(f)
}

fn peer_uid(s: &UnixStream) -> Option<u32> {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let r = unsafe {
        libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED,
                         &mut cred as *mut _ as *mut libc::c_void, &mut len)
    };
    (r == 0).then_some(cred.uid)
}

fn main() -> io::Result<()> {
    let Some(user) = std::env::args().nth(1) else {
        eprintln!("usage: rust-bar-keyd <user>   (the one user allowed to use the key helper)");
        std::process::exit(2);
    };
    let uid = uid_of(&user)?;
    let mut uinput = make_uinput()?;

    let _ = fs::create_dir_all("/run/rust-bar");
    let _ = fs::remove_file(SOCKET);
    let listener = UnixListener::bind(SOCKET)?;
    let c = CString::new(SOCKET).unwrap();
    unsafe { libc::chown(c.as_ptr(), uid, u32::MAX) };
    fs::set_permissions(SOCKET, fs::Permissions::from_mode(0o600))?;

    let watch = input_watch()?; // before the first scan, so nothing slips between the two
    let mut kbds: Vec<(String, File)> = vec![];
    open_new(&mut kbds);
    if kbds.is_empty() {
        eprintln!("rust-bar-keyd: no keyboard found; exiting so systemd retries");
        std::process::exit(1);
    }
    let mut client: Option<UnixStream> = None;
    let mut inbuf = Vec::new();
    let (mut meta, mut held) = (false, [false; 1024]);

    loop {
        let mut fds: Vec<libc::pollfd> = vec![libc::pollfd { fd: listener.as_raw_fd(), events: libc::POLLIN, revents: 0 }];
        fds.push(libc::pollfd { fd: watch.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        fds.extend(kbds.iter().map(|k| libc::pollfd { fd: k.1.as_raw_fd(), events: libc::POLLIN, revents: 0 }));
        if let Some(c) = &client {
            fds.push(libc::pollfd { fd: c.as_raw_fd(), events: libc::POLLIN, revents: 0 });
        }
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, -1) } < 0 {
            continue;
        }
        let ready = |fd: RawFd| fds.iter().any(|p| p.fd == fd && p.revents != 0);

        if ready(listener.as_raw_fd()) {
            if let Ok((s, _)) = listener.accept() {
                if peer_uid(&s) == Some(uid) {
                    client = Some(s);
                    inbuf.clear();
                }
            }
        }

        if ready(watch.as_raw_fd()) {
            let _ = (&watch).read(&mut [0u8; 4096]); // content irrelevant: just rescan
            open_new(&mut kbds);
        }

        // Keyboard -> app: Fn / Meta / anonymous "other".
        let mut out = String::new();
        for (_, k) in kbds.iter_mut() {
            if !ready(k.as_raw_fd()) {
                continue;
            }
            let mut buf = [0u8; 24 * 64];
            let n = match k.read(&mut buf) {
                Ok(n) if n > 0 => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                // Keyboard went away (e.g. across suspend): exit and let systemd restart us.
                _ => { eprintln!("rust-bar-keyd: keyboard lost, restarting"); std::process::exit(1) }
            };
            for e in buf[..n].chunks_exact(24) {
                let ty = u16::from_ne_bytes([e[16], e[17]]);
                let code = u16::from_ne_bytes([e[18], e[19]]);
                let val = i32::from_ne_bytes([e[20], e[21], e[22], e[23]]);
                if ty != EV_KEY || val == 2 {
                    continue;
                }
                match code {
                    keys::KEY_FN => out += &format!("fn {val}\n"),
                    keys::KEY_LEFTMETA | keys::KEY_RIGHTMETA => {
                        if (val == 1) != meta {
                            meta = val == 1;
                            out += &format!("meta {val}\n");
                        }
                    }
                    _ if meta && val == 1 => out += "other\n",
                    _ => {}
                }
            }
        }
        if !out.is_empty() {
            if let Some(c) = &mut client {
                if c.write_all(out.as_bytes()).is_err() {
                    client = None;
                }
            }
        }

        // App -> uinput.
        let mut drop_client = false;
        if let Some(c) = &mut client {
            if ready(c.as_raw_fd()) {
                let mut buf = [0u8; 1024];
                match c.read(&mut buf) {
                    Ok(0) | Err(_) => drop_client = true,
                    Ok(n) => inbuf.extend_from_slice(&buf[..n]),
                }
                while let Some(pos) = inbuf.iter().position(|&b| b == b'\n') {
                    let line: Vec<u8> = inbuf.drain(..=pos).collect();
                    let line = String::from_utf8_lossy(&line);
                    let mut w = line.split_whitespace();
                    if let (Some("key"), Some(code), Some(down)) = (w.next(), w.next(), w.next()) {
                        let (Ok(code), down) = (code.parse::<u16>(), down == "1") else { continue };
                        if !keys::allowed(code) || (code as usize) >= held.len() {
                            continue;
                        }
                        held[code as usize] = down;
                        let mut ev = event(EV_KEY, code, down as i32).to_vec();
                        ev.extend_from_slice(&event(EV_SYN, 0, 0));
                        let _ = uinput.write_all(&ev);
                    }
                }
            }
        }
        if drop_client {
            client = None;
            // Never leave a key stuck down if the app goes away mid-press.
            for code in 0..held.len() {
                if std::mem::take(&mut held[code]) {
                    let mut ev = event(EV_KEY, code as u16, 0).to_vec();
                    ev.extend_from_slice(&event(EV_SYN, 0, 0));
                    let _ = uinput.write_all(&ev);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn selects_internal_and_kanata_only() {
        let d = "N: Name=\"Apple Inc. Apple Internal Keyboard / Trackpad\"\nH: Handlers=sysrq kbd leds event10\n\n\
N: Name=\"Apple Inc. Apple Internal Keyboard / Trackpad\"\nH: Handlers=event13 mouse1\n\n\
N: Name=\"kanata\"\nH: Handlers=sysrq kbd event23 mouse3 rfkill\n\n\
N: Name=\"Dynamic Function Row Virtual Input Device\"\nH: Handlers=sysrq kbd event24 rfkill\n\n\
N: Name=\"beekeeb piantor\"\nH: Handlers=sysrq kbd leds event4\n";
        assert_eq!(super::select_keyboards(d), ["/dev/input/event10", "/dev/input/event23"]);
    }

    #[test]
    fn event_may_be_the_first_handler() {
        let d = "N: Name=\"kanata\"\nH: Handlers=event30 sysrq kbd\n";
        assert_eq!(super::select_keyboards(d), ["/dev/input/event30"]);
    }
}
