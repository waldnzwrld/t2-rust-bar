# Rust Bar

**A widget Touch Bar for T2 MacBooks running Linux with sway (Arch).** Workspaces, media,
live system graphs, battery, Fn keys, shortcuts, a scriptable "flex" zone, and notifications
that arrive with completely over-the-top entrance effects.

![A notification streak: several notifications in a row set off a flaming banner](docs/streak.gif)

![Desktops, controls and media](docs/main-left.png)
![Flex zone, stats graphs and battery](docs/main-right.png)

It's a single Rust program that draws straight to the Touch Bar's display. When nothing is
happening it uses **no CPU at all**: no polling and no timers. It only wakes up when something
changes, and the bar dims and turns off when you stop using the laptop.

> **Status:** works well on the machine it was built for (MacBookPro16,3, Arch Linux,
> t2linux kernel, sway on Wayland). Other T2 models should work, but haven't been tested yet.
> Reports welcome!

## Features

| | |
|---|---|
| **Workspaces** | One button per sway workspace, coloured along a spectrum. Tap to focus; the list follows workspaces as they're created and removed. A comet flies across to the new one. |
| **Controls** | Brightness and volume keys (any allowlisted key: see [Keys](#keys)). |
| **Media** | Cover art, title, artist and progress from any MPRIS player; previous / play-pause / next. Tap the title to raise the player. |
| **Flex zone** | A slot any script can write text, a progress bar or an image to. Training runs, timers, builds, simulations. See [Flex zone](#flex-zone). |
| **Stats** | CPU, memory, network (download and upload on one graph) and temperature sparklines. |
| **Battery** | An upright battery with the real percentage; green and a bolt while charging, orange and red when low. |
| **Notifications** | Replaces mako (or any other daemon's) popups. Shown for mako's `default-timeout` with a timeout bar; tap to open, ✕ to dismiss. |
| **Fn layer** | Hold Fn for F1–F12. |
| **Cmd layer** | Hold Cmd for your own shortcut buttons: run commands or sway commands. |

### Notification effects

Each notification enters with the next effect in the cycle:

| | |
|---|---|
| Flames | ![](docs/fx-flames.gif) |
| Lasers | ![](docs/fx-lasers.gif) |
| Lightning | ![](docs/fx-lightning.gif) |
| Slam | ![](docs/fx-slam.gif) |
| Shockwave | ![](docs/fx-shockwave.gif) |
| Glitch | ![](docs/fx-glitch.gif) |

Several notifications close together set off a streak banner (top of this page):
*DOUBLE PING! → TRIPLE PING! → PING STORM! → NOTIFICATION FRENZY! → INBOX APOCALYPSE!*

Switching workspaces:

![Workspace switch animation](docs/desktops.gif)

(Screenshots are from the original KDE build.)

The Fn and Cmd layers:

![Fn layer](docs/layer-fn.png)
![Cmd shortcuts layer](docs/layer-meta.png)

## Requirements

- An Intel Mac with a T2 chip and a Touch Bar, running a [t2linux](https://t2linux.org) kernel
  (it needs the `appletbdrm` display driver and the Touch Bar touch input).
- [**tiny-dfr**](https://github.com/AsahiLinux/tiny-dfr) (`sudo pacman -S tiny-dfr`). Rust Bar uses its
  udev rules, which switch the bar into display mode; the installer then disables the tiny-dfr
  *service* so the two don't fight over the display.
- **sway ≥ 1.8** (for `ext-idle-notify-v1`). Workspaces and shortcuts use sway IPC. Media, stats,
  battery, flex and notifications are standard freedesktop interfaces.
- `acl` (for `setfacl`) and Rust via `rustup` (`rustup default stable`) to build.
- **No notification daemon running** (stop mako): Rust Bar must own `org.freedesktop.Notifications`.

## Install

On Arch + sway, follow the guarded step-by-step guide, [INSTALL-ARCH.md](INSTALL-ARCH.md): every step has a check and an undo. The script below does the same in one go.

```sh
git clone https://github.com/waldnzwrld/t2-rust-bar
cd t2-rust-bar
./dist/install.sh
```

The installer asks for your password (sudo) and sets up three things:

1. **`rust-bar-keyd`**, a tiny root helper (system service). It reads the internal keyboard but only
   ever reports Fn and Cmd up/down (never which other key), and presses keys for the bar through a
   virtual keyboard, limited to an [allowlist](#keys). It only talks to your user, over
   `/run/rust-bar/keyd.sock`.
2. **A udev rule** giving your user access to the Touch Bar display and touch input, so the bar
   itself runs as you, not root.
3. **`rust-bar`**, the bar itself, as a systemd user service (without an `[Install]` section: sway starts it).

Two manual steps in `~/.config/sway/config`:

1. Add this line, which starts the bar at each login:
   ```
   exec systemctl --user import-environment WAYLAND_DISPLAY SWAYSOCK && systemctl --user restart rust-bar.service
   ```
2. Remove `exec mako` (and stop the running mako: `pkill -x mako`).

To undo everything and give the bar back to tiny-dfr (then add `exec mako` back to your sway config):

```sh
./dist/install.sh --uninstall
```

## Configure

Everything lives in `~/.config/rust-bar/config.toml`, created with defaults on first run.
**Changes apply as soon as you save.**

The bar is **2008 × 60 px**. It's made of *layers* (`main`, `fn` while Fn is held, `meta` while
Cmd is held), each a list of widgets from left to right:

```toml
[[layers.main]]
widget = "desktops"     # desktops (workspaces) | keys | media | flex | stats | battery | shortcuts | spacer
width = 520             # optional: widgets without a width share what's left
hue_from = 0            # red...
hue_to = 240            # ...to blue

[[layers.main]]
widget = "keys"
id = "controls"         # optional name, so overlays can refer to it
width = 290
keys = ["brightness_down", "brightness_up", "mute", "volume_down", "volume_up"]
```

Notifications are an *overlay* that temporarily covers some main-layer widgets:

```toml
[[overlays]]
widget = "notifications"
cover = ["controls", "media", "flex"]
effects = ["flames", "lasers", "lightning", "slam", "shockwave", "glitch"]   # [] for none
streaks = true
streak_window = 8       # seconds
```

Cmd-layer shortcuts either `run` a shell command or run a `sway` command (anything `swaymsg` takes):

```toml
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
run = 'grim -g "$(slurp)"'

[[shortcuts]]
label = "Close window"
sway = "kill"
color = "#a03030"
```

Other settings, under `[bar]`:

| Setting | Default | |
|---|---|---|
| `dim_after` | `60` | Seconds of inactivity before the bar dims |
| `off_after` | `180` | ...and turns off (it's an OLED, so this prevents burn-in) |
| `gap` | `12` | Space between widgets, in px |
| `flip` | `false` | Set to `true` if the bar draws upside down |
| `meta_hold_ms` | `350` | How long to hold Cmd before the shortcuts appear |

`stats` takes `show = ["cpu", "mem", "net", "temp"]` and `interval` (seconds); `battery` takes
`interval`. Both only sample while the bar is lit.

### Keys

Buttons can send these keys: `f1`–`f12`, `esc`, `mute`, `volume_down`, `volume_up`, `previous`,
`play_pause`, `next`, `brightness_down`, `brightness_up`, `kbd_illum_down`, `kbd_illum_up`.

On models with Esc on the Touch Bar (2016–2019 13" and 15"), add `"esc"` to the start of the
controls and Fn layers.

## Flex zone

Anything can put text, a progress bar or an image in the flex zone:

```sh
rust-bar flex training --text "epoch 7/20 · loss 0.214" --progress 0.35 --color "#7c5cff"
rust-bar flex timer --text "Tea ready in 3:00" --ttl 180
rust-bar flex plot --image loss.png        # scaled to fit; `rust-bar flex --size` gives the exact size
rust-bar flex training --clear
```

Each name is one item; writing it again updates it. The newest item shows, and tapping the zone
cycles through them. Items vanish after `--ttl` seconds, if given.

No CLI needed: write `<name>.json` and/or `<name>.png` into `$XDG_RUNTIME_DIR/rust-bar/flex/`
(write to a temp file, then rename it into place), and delete them to remove the item:

```json
{"text": "epoch 7/20", "progress": 0.35, "color": "#7c5cff", "ttl": 600}
```

## Screenshots and recordings

Only one program can drive the display, so ask the running bar for a capture:

```sh
rust-bar screenshot bar.png
rust-bar record 5 bar.gif      # needs ffmpeg; or give a directory for one PNG per frame
```

`./dist/demo.sh` plays every effect, a workspace switch and a streak.

## How it works

- **Display:** raw DRM dumb buffers on the `appletbdrm` device (portrait 60 × 2008, rotated in
  software), drawn with [tiny-skia](https://github.com/RazrFalcon/tiny-skia) and
  [fontdue](https://github.com/mooman219/fontdue). Only the widgets that changed are redrawn and
  sent.
- **Event loop:** one thread per source (touch, sway IPC, MPRIS, notifications, key helper, inotify,
  Wayland idle) feeding a channel. The main thread sleeps until an event arrives, a widget's next
  deadline, or an animation frame (only while something animates).
- **Power:** D-Bus sockets are connected directly (zbus's default runtime wakes up twice a
  second), stats only sample while the bar is lit, and user idle comes from the compositor
  (`ext-idle-notify-v1`) rather than watching your keyboard.
- **Notifications:** Rust Bar owns `org.freedesktop.Notifications`, so only one notification daemon
  can run at a time.

## Notes

- If you stop `rust-bar`, mako (D-Bus activated) takes notifications back.
- **Remappers (kanata):** a remapper that grabs the internal keyboard silences it for everyone else,
  so the key helper also reads the `kanata` virtual keyboard. The Cmd layer only triggers where Cmd
  stays Super (a remapper that turns Cmd into Ctrl hides it). The Fn layer should be unaffected
  (unverified).
- The Touch Bar firmware doesn't cope with lots of tiny partial updates: they can wedge the
  display until it's reset. Rust Bar always sends whole widgets for that reason.
- Logs: `journalctl --user -u rust-bar` and `journalctl -u rust-bar-keyd`. Run the bar with
  `RUST_BAR_PROF=1` to print per-frame timings.

## Credits

Ported to sway/Arch from [Derrick-Derrickson/t2-rust-bar](https://github.com/Derrick-Derrickson/t2-rust-bar).
Built on the work of the [t2linux](https://t2linux.org) project (kernel drivers) and
[tiny-dfr](https://github.com/AsahiLinux/tiny-dfr). Bundled font: Noto Sans (SIL Open Font
License, see `assets/fonts/OFL.txt`).

## License

[MIT](LICENSE)
