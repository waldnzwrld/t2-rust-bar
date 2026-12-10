//! User idle detection from the compositor (Wayland ext-idle-notify-v1).
//!
//! The compositor (sway ≥ 1.8) tells us when the user has been idle for a given time and when
//! they come back, so we never read the keyboard or poll.

use super::Event;
use std::sync::mpsc::Sender;
use std::thread;
use wayland_client::protocol::{wl_registry, wl_seat::WlSeat};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

struct State {
    seat: Option<WlSeat>,
    notifier: Option<ExtIdleNotifierV1>,
    tx: Sender<Event>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(st: &mut Self, reg: &wl_registry::WlRegistry, ev: wl_registry::Event, _: &(),
             _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = ev {
            match interface.as_str() {
                "wl_seat" if st.seat.is_none() => st.seat = Some(reg.bind(name, version.min(7), qh, ())),
                "ext_idle_notifier_v1" => st.notifier = Some(reg.bind(name, 1, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(_: &mut Self, _: &WlSeat, _: wayland_client::protocol::wl_seat::Event, _: &(),
             _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ExtIdleNotifierV1, ()> for State {
    fn event(_: &mut Self, _: &ExtIdleNotifierV1, _: wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::Event,
             _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

/// The user data is the index of the timeout this notification is for.
impl Dispatch<ExtIdleNotificationV1, usize> for State {
    fn event(st: &mut Self, _: &ExtIdleNotificationV1, ev: ext_idle_notification_v1::Event, which: &usize,
             _: &Connection, _: &QueueHandle<Self>) {
        let idle = match ev {
            ext_idle_notification_v1::Event::Idled => true,
            ext_idle_notification_v1::Event::Resumed => false,
            _ => return,
        };
        let _ = st.tx.send(Event::Idle { which: *which, idle });
    }
}

/// Watch for each of `timeouts_ms`; returns an error if the compositor can't do idle notifications.
pub fn spawn(tx: Sender<Event>, timeouts_ms: &[u32]) -> Result<(), Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env()?;
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    conn.display().get_registry(&qh, ());
    let mut st = State { seat: None, notifier: None, tx };
    queue.roundtrip(&mut st)?;
    let (seat, notifier) = match (&st.seat, &st.notifier) {
        (Some(s), Some(n)) => (s.clone(), n.clone()),
        _ => return Err("compositor has no ext-idle-notify-v1".into()),
    };
    for (i, &ms) in timeouts_ms.iter().enumerate() {
        notifier.get_idle_notification(ms, &seat, &qh, i);
    }
    queue.roundtrip(&mut st)?;
    thread::Builder::new().name("idle".into()).spawn(move || loop {
        if let Err(e) = queue.blocking_dispatch(&mut st) {
            eprintln!("rust-bar: Wayland idle connection lost: {e}");
            return;
        }
    })?;
    Ok(())
}
