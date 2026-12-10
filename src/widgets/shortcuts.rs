//! Your shortcut buttons (the [[shortcuts]] list in the config), shown while Cmd is held.

use super::{button_at, button_span};
use crate::config::Shortcut;
use crate::gfx::{Gfx, Rgb, H};
use crate::widget::{Cmd, Cx, Phase, Rect, Touch, Widget};
use std::time::Instant;

const MARGIN: f32 = 4.0;
const GAP: f32 = 8.0;

pub struct Shortcuts {
    items: Vec<Shortcut>,
    pressed: Option<usize>,
}

impl Shortcuts {
    pub fn new(items: &[Shortcut]) -> Self {
        Shortcuts { items: items.to_vec(), pressed: None }
    }
}

impl Widget for Shortcuts {
    fn touch(&mut self, t: Touch, w: f32, cx: &mut Cx) -> bool {
        let at = button_at(t.x, self.items.len(), w, MARGIN, GAP);
        let before = self.pressed;
        match t.phase {
            Phase::Down => self.pressed = at,
            Phase::Move => if at != self.pressed { self.pressed = None },
            Phase::Cancel => self.pressed = None,
            Phase::Up => if let Some(i) = self.pressed.take() {
                let s = &self.items[i];
                if let Some(cmd) = &s.run { cx.cmds.push(Cmd::Run(cmd.clone())); }
                if let Some(k) = &s.sway { cx.cmds.push(Cmd::Sway(k.clone())); }
            },
        }
        before != self.pressed
    }

    fn draw(&mut self, g: &mut Gfx, r: Rect, _: Instant) {
        let n = self.items.len();
        if n == 0 {
            g.text("Add [[shortcuts]] to ~/.config/rust-bar/config.toml", r.x + 12.0, 36.0, 16.0, false, Rgb::grey(0.6), r.w);
            return;
        }
        for (i, s) in self.items.iter().enumerate() {
            let (x, w) = button_span(i, n, r.w, MARGIN, GAP);
            let mut bg = s.color.as_deref().and_then(Rgb::hex).unwrap_or(Rgb(0.18, 0.3, 0.5));
            if self.pressed == Some(i) { bg = bg.mix(Rgb::WHITE, 0.3); }
            g.rrect(r.x + x, 4.0, w, H - 8.0, 10.0, bg);
            g.text_centered(&s.label, r.x + x + w / 2.0, H / 2.0, 17.0, true, Rgb::WHITE, w - 12.0);
        }
    }
}
