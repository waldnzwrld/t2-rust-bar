//! Touch Bar touch input: a thread blocked on the evdev device, reporting touches in bar pixels.

use super::Event;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::sync::mpsc::Sender;
use std::thread;

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const BTN_TOUCH: u16 = 0x14a;
const ABS_X: u16 = 0;

fn find_device(name: &str) -> io::Result<String> {
    find_in(&fs::read_to_string("/proc/bus/input/devices")?, name)
}

fn find_in(devices: &str, name: &str) -> io::Result<String> {
    for block in devices.split("\n\n") {
        if !block.lines().any(|l| l.starts_with("N: Name=") && l.contains(name)) {
            continue;
        }
        // `H: Handlers=event15 mouse2`: strip the prefix first, or the first token is `Handlers=event15`.
        if let Some(ev) = block.lines().filter_map(|l| l.strip_prefix("H: Handlers="))
            .flat_map(str::split_whitespace).find(|w| w.starts_with("event"))
        {
            return Ok(format!("/dev/input/{ev}"));
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, format!("input device {name:?} not found")))
}

pub fn spawn(tx: Sender<Event>, bar_length: usize) -> io::Result<()> {
    let mut dev = File::open(find_device("Touch Bar Display Touchpad")?)?;
    let fd = dev.as_raw_fd();

    // Grab it so the compositor doesn't also treat the Touch Bar as a touchpad.
    let grab = (1u64 << 30) | (4 << 16) | ((b'E' as u64) << 8) | 0x90;
    if unsafe { libc::ioctl(fd, grab as _, 1 as libc::c_int) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut absinfo = [0i32; 6];
    let get_abs = (2u64 << 30) | (24 << 16) | ((b'E' as u64) << 8) | (0x40 + ABS_X as u64);
    if unsafe { libc::ioctl(fd, get_abs as _, absinfo.as_mut_ptr()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let max = (absinfo[2] as i64 + 1).max(1);

    thread::Builder::new().name("touch".into()).spawn(move || {
        let mut buf = [0u8; 24 * 64];
        let (mut raw_x, mut down) = (0i64, false);
        let mut last = (false, -1i32);
        loop {
            let n = match dev.read(&mut buf) {
                Ok(n) if n > 0 => n,
                Ok(_) => return,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => { eprintln!("rust-bar: touch read failed: {e}"); return; }
            };
            for ev in buf[..n].chunks_exact(24) {
                let typ = u16::from_ne_bytes([ev[16], ev[17]]);
                let code = u16::from_ne_bytes([ev[18], ev[19]]);
                let val = i32::from_ne_bytes([ev[20], ev[21], ev[22], ev[23]]);
                match (typ, code) {
                    (EV_ABS, ABS_X) => raw_x = val as i64,
                    (EV_KEY, BTN_TOUCH) => down = val != 0,
                    (EV_SYN, _) => {
                        let x = (raw_x * bar_length as i64 / max) as i32;
                        if (down, x) != last {
                            last = (down, x);
                            if tx.send(Event::Touch { down, x }).is_err() {
                                return;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn event_may_be_the_first_handler() {
        let d = "N: Name=\"Apple Inc. Touch Bar Display Touchpad\"\nH: Handlers=event15 mouse2 \n\n\
N: Name=\"Other\"\nH: Handlers=mouse0 event3 \n";
        assert_eq!(super::find_in(d, "Touch Bar Display Touchpad").unwrap(), "/dev/input/event15");
        assert_eq!(super::find_in(d, "Other").unwrap(), "/dev/input/event3");
        assert!(super::find_in(d, "Nope").is_err());
    }
}
