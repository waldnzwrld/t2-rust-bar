//! Now playing (MPRIS): art, title, artist, progress, and previous / play-pause / next.
//! Tap the title to bring the player to the front.

use crate::gfx::{Gfx, Rgb, H};
use crate::sources::{Event, MediaInfo};
use crate::widget::{Cmd, Cx, Phase, Rect, Touch, Widget};
use std::time::{Duration, Instant};

const BTN: f32 = 110.0;
const BUTTONS: [(&str, &str); 3] = [("previous", "Previous"), ("play_pause", "PlayPause"), ("next", "Next")];

pub struct Media {
    info: Option<MediaInfo>,
    pressed: Option<usize>, // 0..3 buttons, 3 = title area
    last_tick: Instant,
}

impl Media {
    pub fn new() -> Self {
        Media { info: None, pressed: None, last_tick: Instant::now() }
    }

    fn part_at(x: f32, w: f32) -> usize {
        let bx = w - 3.0 * BTN;
        if x >= bx { (((x - bx) / BTN) as usize).min(2) } else { 3 }
    }
}

impl Widget for Media {
    fn event(&mut self, ev: &Event, _: &mut Cx) -> bool {
        let Event::Media(info) = ev else { return false };
        self.info = info.clone();
        true
    }

    // Progress moves once a second while playing (and only while the bar is lit).
    fn deadline(&self) -> Option<Instant> {
        self.info.as_ref().filter(|i| i.playing && i.length_us > 0).map(|_| self.last_tick + Duration::from_secs(1))
    }

    fn tick(&mut self, cx: &mut Cx) -> bool {
        if self.deadline().is_some_and(|d| d <= cx.now) {
            self.last_tick = cx.now;
            return true;
        }
        false
    }

    fn touch(&mut self, t: Touch, w: f32, cx: &mut Cx) -> bool {
        let part = Self::part_at(t.x, w);
        let before = self.pressed;
        match t.phase {
            Phase::Down => self.pressed = Some(part),
            Phase::Move => if Some(part) != self.pressed { self.pressed = None },
            Phase::Up => match self.pressed.take() {
                Some(3) => cx.cmds.push(Cmd::Media("Raise")),
                Some(i) => cx.cmds.push(Cmd::Media(BUTTONS[i].1)),
                None => {}
            },
            Phase::Cancel => self.pressed = None,
        }
        before != self.pressed
    }

    fn draw(&mut self, g: &mut Gfx, r: Rect, now: Instant) {
        let bx = r.right() - 3.0 * BTN;
        let has = self.info.is_some();
        for (i, (icon, _)) in BUTTONS.iter().enumerate() {
            let x = bx + i as f32 * BTN;
            if self.pressed == Some(i) {
                g.rrect(x + 3.0, 4.0, BTN - 6.0, H - 8.0, 9.0, Rgb::grey(0.35));
            }
            let playing = self.info.as_ref().is_some_and(|m| m.playing);
            let name = if *icon == "play_pause" { if playing { "pause" } else { "play" } } else { icon };
            g.icon(name, x + BTN / 2.0, H / 2.0, 42.0, Rgb::grey(if has { 0.92 } else { 0.35 }));
        }

        let mut tx = r.x + 6.0;
        if self.pressed == Some(3) {
            g.rrect(r.x, 2.0, bx - r.x - 4.0, H - 4.0, 9.0, Rgb::grey(0.18));
        }
        let Some(m) = &self.info else {
            g.text("Nothing playing", tx, 36.0, 16.0, false, Rgb::grey(0.4), bx - tx);
            return;
        };
        if let Some(art) = &m.art {
            g.image(art, tx, 6.0, 48.0, 48.0);
            tx += 56.0;
        }
        let tw = bx - tx - 8.0;
        let title = if m.title.is_empty() { m.bus.trim_start_matches("org.mpris.MediaPlayer2.") } else { &m.title };
        g.text(title, tx, 24.0, 17.0, true, Rgb::WHITE, tw);
        g.text(&m.artist, tx, 44.0, 14.0, false, Rgb::grey(0.65), tw);
        if m.length_us > 0 {
            let p = m.position(now) as f32 / m.length_us as f32;
            g.rrect(tx, 52.0, tw, 3.0, 1.5, Rgb::grey(0.25));
            g.rrect(tx, 52.0, tw * p, 3.0, 1.5, Rgb::grey(0.85));
        }
    }
}
