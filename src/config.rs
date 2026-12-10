//! ~/.config/rust-bar/config.toml: which widgets go where. Reloaded live when saved.

use serde::Deserialize;
use std::collections::HashMap;

pub const DEFAULT: &str = r##"# Rust Bar layout: ~/.config/rust-bar/config.toml. Saved changes apply immediately.
#
# Each layer is a list of widgets, left to right. Every widget takes:
#   widget = "<kind>"   desktops | keys | media | flex | stats | battery | shortcuts | spacer
#   id     = "<name>"   optional, defaults to the kind (overlays refer to widgets by id)
#   width  = <px>       optional; widgets without a width share the space left over
# plus its own options (see below). The bar is 2008 px long and 60 px tall.

[bar]
dim_after = 60      # seconds without use before the bar dims
off_after = 180     # ...and turns off (protects the OLED from burn-in)
gap = 12            # space between widgets
flip = false        # set true if the bar draws upside down
meta_hold_ms = 350  # how long to hold Cmd before the shortcuts layer shows

# The normal layer.
[[layers.main]]
widget = "desktops"
width = 520
hue_from = 0        # red
hue_to = 240        # blue

[[layers.main]]
widget = "keys"
id = "controls"
width = 290
keys = ["brightness_down", "brightness_up", "mute", "volume_down", "volume_up"]
# Models with Esc on the bar (2016-2019 13" and 15"): add "esc" to the front of this list.

[[layers.main]]
widget = "media"
width = 300

[[layers.main]]
widget = "flex"
width = 300

[[layers.main]]
widget = "stats"
show = ["cpu", "mem", "net", "temp"]
interval = 2        # seconds between samples (only while the bar is lit)

[[layers.main]]
widget = "battery"
width = 32
interval = 15       # seconds between readings (only while the bar is lit)

# Shown while Fn is held.
[[layers.fn]]
widget = "keys"
keys = ["f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12"]

# Shown while Cmd is held (after meta_hold_ms).
[[layers.meta]]
widget = "shortcuts"

# Overlays temporarily cover widgets of the main layer.
[[overlays]]
widget = "notifications"
cover = ["controls", "media", "flex"]
# Entrance effects, played in turn: flames, lasers, lightning, slam, shockwave, glitch ([] = none)
effects = ["flames", "lasers", "lightning", "slam", "shockwave", "glitch"]
streaks = true          # banner when several arrive close together
streak_window = 8       # seconds

# Shortcut buttons for the Cmd layer: `run` a shell command, or `sway` = any sway command
# (as for `swaymsg`, e.g. "floating toggle", "kill", "workspace back_and_forth").
[[shortcuts]]
label = "Terminal"
run = "foot"

[[shortcuts]]
label = "Float"
sway = "floating toggle"

[[shortcuts]]
label = "Fullscreen"
sway = "fullscreen toggle"

[[shortcuts]]
label = "Screenshot"
run = "grim -g \"$(slurp)\""

[[shortcuts]]
label = "Close window"
sway = "kill"
color = "#a03030"
"##;

#[derive(Deserialize)]
pub struct Config {
    #[serde(default)]
    pub bar: Bar,
    #[serde(default)]
    pub layers: HashMap<String, Vec<toml::Table>>,
    #[serde(default)]
    pub overlays: Vec<toml::Table>,
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
}

#[derive(Deserialize, Clone)]
#[serde(default)]
pub struct Bar {
    pub dim_after: u64,
    pub off_after: u64,
    pub gap: f32,
    pub flip: bool,
    pub meta_hold_ms: u64,
}

impl Default for Bar {
    fn default() -> Self {
        Bar { dim_after: 60, off_after: 180, gap: 12.0, flip: false, meta_hold_ms: 350 }
    }
}

#[derive(Deserialize, Clone)]
pub struct Shortcut {
    pub label: String,
    pub run: Option<String>,
    pub sway: Option<String>,
    pub color: Option<String>,
}

impl Config {
    pub fn parse(s: &str) -> Result<Config, String> {
        toml::from_str(s).map_err(|e| e.to_string())
    }

    /// Load the user's config, creating it from the default on first run.
    pub fn load() -> Result<Config, String> {
        let path = crate::sources::watch::config_dir().join("config.toml");
        match std::fs::read_to_string(&path) {
            Ok(s) => Config::parse(&s),
            Err(_) => {
                let _ = std::fs::create_dir_all(path.parent().unwrap());
                let _ = std::fs::write(&path, DEFAULT);
                Config::parse(DEFAULT)
            }
        }
    }
}

/// Helpers for reading widget options out of a TOML table.
pub trait Opts {
    fn str(&self, k: &str) -> Option<&str>;
    fn num(&self, k: &str) -> Option<f32>;
    fn strs(&self, k: &str) -> Vec<String>;
}

impl Opts for toml::Table {
    fn str(&self, k: &str) -> Option<&str> {
        self.get(k)?.as_str()
    }
    fn num(&self, k: &str) -> Option<f32> {
        let v = self.get(k)?;
        v.as_float().map(|f| f as f32).or_else(|| v.as_integer().map(|i| i as f32))
    }
    fn strs(&self, k: &str) -> Vec<String> {
        self.get(k).and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_parses_with_sway_shortcuts() {
        let c = Config::parse(DEFAULT).unwrap();
        assert_eq!(c.shortcuts.len(), 5);
        assert!(c.shortcuts.iter().all(|s| s.run.is_some() != s.sway.is_some()));
        assert_eq!(c.shortcuts[3].run.as_deref(), Some("grim -g \"$(slurp)\""));
    }
}
