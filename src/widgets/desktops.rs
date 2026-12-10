//! Sway workspaces: one coloured button each, labelled with its name; the focused one lit.

use super::{button_at, button_span};
use crate::config::Opts;
use crate::fx::{self, clamp01, ease_in_out, ease_out_cubic, lerp};
use crate::gfx::{Gfx, Rgb, H};
use tiny_skia::BlendMode;
use crate::sources::Event;
use crate::widget::{Cmd, Cx, Phase, Rect, Touch, Widget};
use std::time::Instant;

const MARGIN: f32 = 4.0;
const GAP: f32 = 8.0;
const INSET_ACTIVE: f32 = 4.0;
const INSET_IDLE: f32 = 13.0;
const TAU: f32 = 0.05;
const FLY: f32 = 0.32;   // comet flight time
const BURST: f32 = 0.5;  // arrival burst

pub struct Desktops {
    list: Vec<(String, String)>,
    current: String,
    levels: Vec<f32>,
    last_frame: Instant,
    pressed: Option<usize>,
    hues: (f32, f32),
    /// Desktop switch in flight: (from, to, start, seed).
    trans: Option<(usize, usize, Instant, u32)>,
    switches: u32,
}

impl Desktops {
    pub fn new(o: &toml::Table) -> Self {
        Desktops {
            list: vec![], current: String::new(), levels: vec![], last_frame: Instant::now(), pressed: None, trans: None, switches: 0,
            hues: (o.num("hue_from").unwrap_or(0.0) / 360.0, o.num("hue_to").unwrap_or(240.0) / 360.0),
        }
    }

    fn target(&self, i: usize) -> f32 {
        if self.list[i].0 == self.current { 1.0 } else { 0.0 }
    }

    fn colour(&self, i: usize, level: f32) -> Rgb {
        let n = self.list.len();
        let hue = if n > 1 { self.hues.0 + (self.hues.1 - self.hues.0) * i as f32 / (n - 1) as f32 } else { self.hues.0 };
        Rgb::hsv(hue, 0.9, 0.28 + 0.72 * level)
    }

    /// The comet flying from the old desktop to the new one, then bursting on arrival.
    fn draw_switch(&self, g: &mut Gfx, r: Rect, now: Instant) {
        let Some((from, to, start, seed)) = self.trans else { return };
        let n = self.list.len();
        if from >= n || to >= n { return; }
        let t = (now - start).as_secs_f32();
        let centre = |i: usize| { let (x, w) = button_span(i, n, r.w, MARGIN, GAP); r.x + x + w / 2.0 };
        let (x0, x1) = (centre(from), centre(to));
        let (c0, c1) = (self.colour(from, 1.0), self.colour(to, 1.0));
        g.blend = BlendMode::Screen;
        if t < FLY {
            for k in (0..16).rev() {
                let p = ease_in_out(t / FLY - k as f32 * 0.025);
                if p <= 0.0 { continue; }
                let x = lerp(x0, x1, p);
                let y = H / 2.0 + (p * std::f32::consts::PI * 2.0).sin() * 9.0;
                let fade = 1.0 - k as f32 / 16.0;
                g.alpha = fade * 0.9;
                g.glow(x, y, 6.0 + 20.0 * fade, c0.mix(c1, p));
                if k == 0 { g.glow(x, y, 9.0, Rgb::WHITE); }
            }
        } else {
            let b = (t - FLY) / BURST;
            let k = 1.0 - clamp01(b);
            g.alpha = k;
            g.glow(x1, H / 2.0, 30.0 + 40.0 * b, Rgb::WHITE.mix(c1, 0.3));
            g.reset_style();
            g.alpha = k;
            let rad = 8.0 + ease_out_cubic(b) * 75.0;
            g.beam(&[(x1 - rad, H / 2.0 - 1.0), (x1 - rad * 0.9, 4.0), (x1 + rad * 0.9, 4.0), (x1 + rad, H / 2.0 - 1.0),
                     (x1 + rad * 0.9, H - 4.0), (x1 - rad * 0.9, H - 4.0), (x1 - rad, H / 2.0 - 1.0)], 1.6, c1);
            g.alpha = 1.0;
            fx::sparks(g, seed, t - FLY, x1, H / 2.0, 24, 420.0, BURST, c1);
        }
        g.reset_style();
    }
}

impl Widget for Desktops {
    fn event(&mut self, ev: &Event, _: &mut Cx) -> bool {
        let Event::Desktops { list, current } = ev else { return false };
        if list.iter().map(|d| &d.0).ne(self.list.iter().map(|d| &d.0)) {
            self.levels = list.iter().map(|d| if d.0 == *current { 1.0 } else { 0.0 }).collect();
            self.pressed = None;
        }
        let old = self.list.iter().position(|d| d.0 == self.current);
        let new = list.iter().position(|d| d.0 == *current);
        if let (Some(a), Some(b)) = (old, new) {
            if a != b && self.list.len() == list.len() {
                self.switches += 1;
                self.trans = Some((a, b, Instant::now(), self.switches.wrapping_mul(2654435761)));
            }
        }
        self.list = list.clone();
        self.current = current.clone();
        self.last_frame = Instant::now();
        true
    }

    fn animating(&self) -> bool {
        self.trans.is_some() || (0..self.list.len()).any(|i| self.levels[i] != self.target(i))
    }

    fn touch(&mut self, t: Touch, w: f32, cx: &mut Cx) -> bool {
        let at = button_at(t.x, self.list.len(), w, MARGIN, GAP);
        let before = self.pressed;
        match t.phase {
            Phase::Down => self.pressed = at,
            Phase::Move => if at != self.pressed { self.pressed = None },
            Phase::Up => {
                if let Some(i) = self.pressed.take() {
                    cx.cmds.push(Cmd::SwitchDesktop(self.list[i].0.clone()));
                }
            }
            Phase::Cancel => self.pressed = None,
        }
        before != self.pressed
    }

    fn draw(&mut self, g: &mut Gfx, r: Rect, now: Instant) {
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        let k = 1.0 - (-dt / TAU).exp();
        let n = self.list.len();
        for i in 0..n {
            let target = self.target(i);
            let lv = &mut self.levels[i];
            *lv += (target - *lv) * k;
            if (target - *lv).abs() < 0.004 { *lv = target; }
        }
        for i in 0..n {
            let lv = self.levels[i];
            let (x, w) = button_span(i, n, r.w, MARGIN, GAP);
            let inset = INSET_IDLE + (INSET_ACTIVE - INSET_IDLE) * lv;
            let mut c = self.colour(i, lv);
            if self.pressed == Some(i) { c = c.mix(Rgb::WHITE, 0.35); }
            g.rrect(r.x + x, inset, w, H - 2.0 * inset, 12.0, c);
            let t = 0.92 - 0.82 * lv;
            g.text_centered(&self.list[i].1, r.x + x + w / 2.0, H / 2.0, 20.0 + 6.0 * lv, true, Rgb::grey(t), w);
        }
        if let Some((_, _, start, _)) = self.trans {
            if (now - start).as_secs_f32() >= FLY + BURST { self.trans = None; }
        }
        self.draw_switch(g, r, now);
    }
}
