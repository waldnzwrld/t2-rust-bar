//! sway workspaces over i3-ipc (`$SWAYSOCK`).

use super::Event;
use serde_json::Value;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

const MAGIC: &[u8; 6] = b"i3-ipc";
const RUN_COMMAND: u32 = 0;
const GET_WORKSPACES: u32 = 1;
const SUBSCRIBE: u32 = 2;
const EVENT_WORKSPACE: u32 = 0x8000_0000;
const MAX_PAYLOAD: usize = 1 << 20;

#[derive(Clone)]
pub struct Sway;

impl Sway {
    pub fn spawn(tx: Sender<Event>) -> Self {
        thread::Builder::new().name("sway".into()).spawn(move || loop {
            if let Err(e) = watch(&tx) {
                eprintln!("rust-bar: sway IPC: {e}");
            }
            thread::sleep(Duration::from_secs(3));
        }).expect("spawn sway thread");
        Sway
    }

    /// sway doesn't unescape inside quotes, so a name containing `"` can't be addressed (logged error).
    pub fn switch_to(&self, id: &str) {
        self.command(&format!("workspace \"{id}\""));
    }

    pub fn command(&self, cmd: &str) {
        let cmd = cmd.to_owned();
        thread::spawn(move || {
            if let Err(e) = run(&cmd) {
                eprintln!("rust-bar: sway IPC: {e}");
            }
        });
    }
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_owned())
}

fn connect() -> io::Result<UnixStream> {
    let path = std::env::var_os("SWAYSOCK").or_else(|| std::env::var_os("I3SOCK"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "SWAYSOCK not set"))?;
    UnixStream::connect(path)
}

fn encode(ty: u32, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(14 + payload.len());
    f.extend_from_slice(MAGIC);
    f.extend_from_slice(&(payload.len() as u32).to_ne_bytes());
    f.extend_from_slice(&ty.to_ne_bytes());
    f.extend_from_slice(payload);
    f
}

fn read_frame(r: &mut impl Read) -> io::Result<(u32, Vec<u8>)> {
    let mut h = [0u8; 14];
    r.read_exact(&mut h)?;
    if &h[..6] != MAGIC {
        return Err(bad("bad magic"));
    }
    let len = u32::from_ne_bytes(h[6..10].try_into().unwrap()) as usize;
    let ty = u32::from_ne_bytes(h[10..14].try_into().unwrap());
    if len > MAX_PAYLOAD {
        return Err(bad("oversized frame"));
    }
    let mut p = vec![0u8; len];
    r.read_exact(&mut p)?;
    Ok((ty, p))
}

/// One request on a fresh connection (a subscribed socket would interleave events).
fn request(ty: u32, payload: &[u8]) -> io::Result<Vec<u8>> {
    let mut s = connect()?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.write_all(&encode(ty, payload))?;
    Ok(read_frame(&mut s)?.1)
}

fn run(cmd: &str) -> io::Result<()> {
    let reply: Value = serde_json::from_slice(&request(RUN_COMMAND, cmd.as_bytes())?)?;
    for r in reply.as_array().into_iter().flatten() {
        if r["success"] == false {
            eprintln!("rust-bar: sway: {}", r["error"].as_str().unwrap_or("command failed"));
        }
    }
    Ok(())
}

/// num ascending; `num == -1` (non-numeric names) after, in sway's order (stable sort).
fn parse_workspaces(json: &[u8]) -> io::Result<(Vec<(String, String)>, String)> {
    let v: Value = serde_json::from_slice(json)?;
    let mut ws: Vec<(i64, &str, bool)> = v.as_array().ok_or_else(|| bad("workspaces not an array"))?
        .iter()
        .filter_map(|w| Some((w["num"].as_i64().unwrap_or(-1), w["name"].as_str()?, w["focused"] == true)))
        .collect();
    ws.sort_by_key(|w| if w.0 < 0 { i64::MAX } else { w.0 });
    let current = ws.iter().find(|w| w.2).map(|w| w.1.to_owned()).unwrap_or_default();
    let list = ws.iter().map(|w| (w.1.to_owned(), w.1.to_owned())).collect();
    Ok((list, current))
}

fn send_state(tx: &Sender<Event>) -> io::Result<()> {
    let (list, current) = parse_workspaces(&request(GET_WORKSPACES, b"")?)?;
    tx.send(Event::Desktops { list, current }).map_err(|_| io::Error::other("receiver gone"))
}

/// Blocks: sends the workspace list now and again on every workspace event.
fn watch(tx: &Sender<Event>) -> io::Result<()> {
    let mut s = connect()?;
    send_state(tx)?;
    s.write_all(&encode(SUBSCRIBE, br#"["workspace"]"#))?;
    let (_, reply) = read_frame(&mut s)?;
    let ok: Value = serde_json::from_slice(&reply)?;
    if ok["success"] != true {
        return Err(bad("subscribe refused"));
    }
    // Events may have landed between the query and the subscribe.
    send_state(tx)?;
    loop {
        if read_frame(&mut s)?.0 == EVENT_WORKSPACE {
            send_state(tx)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let f = encode(GET_WORKSPACES, b"[1]");
        assert_eq!(read_frame(&mut &f[..]).unwrap(), (GET_WORKSPACES, b"[1]".to_vec()));
        assert!(read_frame(&mut &f[..f.len() - 1]).is_err());
    }

    #[test]
    fn workspace_order() {
        let j = br#"[{"num":-1,"name":"web"},{"num":3,"name":"3"},{"num":1,"name":"1","focused":true},{"num":-1,"name":"mail"}]"#;
        let (list, cur) = parse_workspaces(j).unwrap();
        let names: Vec<_> = list.iter().map(|d| d.0.as_str()).collect();
        assert_eq!(names, ["1", "3", "web", "mail"]);
        assert_eq!(cur, "1");
    }
}
