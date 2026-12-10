//! The widget framework: every zone on the bar is a `Widget` placed by the config.

use crate::gfx::Gfx;
use crate::sources::Event;
use std::time::Instant;

/// A horizontal span of the bar (widgets always get the full 60 px height).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub w: f32,
}

impl Rect {
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn contains(&self, x: f32) -> bool { x >= self.x && x < self.right() }
    pub fn overlaps(&self, o: &Rect) -> bool { self.x < o.right() && o.x < self.right() }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase { Down, Move, Up, Cancel }

/// A touch, with `x` relative to the widget's left edge.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub phase: Phase,
    pub x: f32,
}

/// Things widgets ask the app to do.
#[derive(Debug, Clone)]
pub enum Cmd {
    SwitchDesktop(String),
    Key { code: u16, down: bool },
    Media(&'static str),            // MPRIS method: "PlayPause", "Next", "Previous", "Raise"
    NotifyInvoke { id: u32, action: String },
    NotifyClosed { id: u32, reason: u32 }, // 1 expired, 2 dismissed, 3 closed by the app
    Run(String),                    // shell command
    Sway(String),                   // sway command, as for `swaymsg`
    Wake,                           // light the bar up (e.g. a notification arrived)
}

/// Context handed to widgets: the time, whether the bar is lit, and an outbox for commands.
pub struct Cx {
    pub now: Instant,
    #[allow(dead_code)] // available to widgets that want it
    pub lit: bool,
    pub cmds: Vec<Cmd>,
}

pub trait Widget {
    /// An event from a source arrived. Return true if the widget needs redrawing.
    fn event(&mut self, _ev: &Event, _cx: &mut Cx) -> bool { false }

    /// When this widget next needs `tick` (timers, sampling). Only asked while the bar is lit.
    fn deadline(&self) -> Option<Instant> { None }

    /// Called whenever any deadline passes. Return true to redraw.
    fn tick(&mut self, _cx: &mut Cx) -> bool { false }

    /// True while running an animation: the widget is redrawn every frame.
    fn animating(&self) -> bool { false }

    /// A touch that started on this widget. `w` is the widget's width. Return true to redraw.
    fn touch(&mut self, _t: Touch, _w: f32, _cx: &mut Cx) -> bool { false }

    /// Draw into `r` (already cleared to black).
    fn draw(&mut self, g: &mut Gfx, r: Rect, now: Instant);

    /// Overlays only: whether the overlay is currently covering the bar.
    fn active(&self) -> bool { true }

    /// Overlays only: true while running an effect that draws across the whole bar
    /// (everything underneath is then redrawn each frame and the overlay isn't clipped).
    fn spill(&self, _now: Instant) -> bool { false }

    /// Overlays only: how much the overlay blacks out the widgets beneath it (1 = fully,
    /// 0 = not at all). Values in between fade them, e.g. while a card arrives or leaves.
    fn cover(&self, _now: Instant) -> f32 { 1.0 }
}
