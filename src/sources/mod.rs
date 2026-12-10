//! Event sources. Each runs on its own thread, blocks on its own file descriptor or bus,
//! and sends `Event`s to the main loop. Nothing here polls on a timer.

pub mod idle;
pub mod keyd;
pub mod mpris;
pub mod notify;
pub mod sway;
pub mod touch;
pub mod watch;

pub use mpris::MediaInfo;
pub use notify::Notification;
pub use watch::FlexItem;

#[derive(Clone)]
pub enum Event {
    /// Raw touch on the bar: finger down/up and its x in bar pixels.
    Touch { down: bool, x: i32 },
    /// Sway workspaces (name, label) and the focused one's name.
    Desktops { list: Vec<(String, String)>, current: String },
    /// Compositor idle notification `which` (index into the idle timeouts) fired or cleared.
    Idle { which: usize, idle: bool },
    /// From the root key helper.
    Key(KeyMsg),
    /// The media player to show, if any.
    Media(Option<MediaInfo>),
    /// Notification server.
    NotifyShow(Notification),
    NotifyClose(u32),
    /// Flex zone item added/updated, or removed (by name).
    FlexSet(FlexItem),
    FlexRemove(String),
    /// ~/.config/rust-bar/config.toml changed.
    ConfigChanged,
    /// `rust-bar screenshot` / `record` left a request in the runtime dir.
    CaptureRequest,
}

#[derive(Clone, Copy, Debug)]
pub enum KeyMsg {
    Fn(bool),
    Meta(bool),
    /// Some other key was pressed while Cmd was held.
    Other,
}
