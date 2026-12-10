# Installing Rust Bar on Arch + sway (guarded, step by step)

This is the manual, reversible alternative to `dist/install.sh`. The script does everything in one
go; here every step has a **Check** (how you know it worked) and an **Undo** (how to take just that
step back). Nothing here is run for you. Do the steps in order and stop at the first Check that fails.

Written for: T2 MacBook Pro, Arch, `linux-t2` kernel, sway 1.12, `tiny-dfr` (currently driving the
bar), `mako` (notifications), `kanata` (keyboard remapper). Paths and device numbers below are from
this machine on 2026-12-10; the **Check** blocks tell you how to confirm them.

## What gets changed

| # | Change | Needs root | Reverted by |
|---|---|---|---|
| 1 | Build `target/release/{rust-bar,rust-bar-keyd}` in the repo | no | `cargo clean` |
| 1b | **Dry trial**: stop tiny-dfr, grant a temporary ACL, run the bar by hand. No files written, no root files installed; the ACL vanishes on reboot | yes (sudo) | Ctrl-C + start tiny-dfr |
| 2 | udev rule `/etc/udev/rules.d/80-rust-bar.rules` (ACL: your user may open the bar's display + touch input) | yes | delete file |
| 3 | `rust-bar-keyd`: root helper at `/usr/local/bin` + system unit (Fn/Cmd state, key buttons) | yes | stop + delete |
| 4 | **Foreground trial** (tiny-dfr stopped for a few minutes, nothing persistent) | yes | Ctrl-C + start tiny-dfr |
| 5 | Persistent switch: drop-in that keeps `tiny-dfr.service` from starting while the helper is installed | yes | delete file |
| 6 | User unit `~/.config/systemd/user/rust-bar.service` + `~/.local/bin/rust-bar` | no | delete files |
| 7 | sway config: start the bar at login, stop starting mako | no | hand-revert the two edits |

Steps 1–4 are a **trial** (1b first, with nothing installed at all; then 2–4 with the root pieces in
place but dormant): after step 4 you can fully revert and be exactly where you started. Steps
5–7 are what make it permanent.

## Know before you start

- **Only one program can drive the bar.** While Rust Bar runs, tiny-dfr must be stopped. tiny-dfr is
  started by a udev rule (`SYSTEMD_WANTS`), not by being enabled, so stopping it by hand is only
  temporary; step 5 is what keeps it away.
- **The bar must own `org.freedesktop.Notifications`.** mako has to go: stopped now, and not started
  by sway. mako is D-Bus activated, so it takes the name back by itself if Rust Bar exits.
- **Dark bar between boot and login.** The bar is a *user* service started by sway, so from boot
  until sway starts the Touch Bar is blank (tiny-dfr would have lit it earlier).
- **kanata:** kanata grabs the internal keyboard, so the key helper also reads kanata's virtual
  keyboard (device name `kanata`). Consequences:
  - Fn layer: *should* work (kanata passes unmapped keys through). Not yet confirmed here; step 4
    tells you how to check.
  - Cmd layer: unreliable. In kanata's `gui` layer Cmd becomes Ctrl, so the helper never sees Meta;
    and your home-row `d`/`k` holds emit Super, which can trigger the layer. Treat the Cmd layer as
    a bonus; the main layer is unaffected.
- **If the bar ever freezes/garbles:** the firmware dislikes partial updates and can wedge. Reboot
  is the guaranteed fix. Reloading `appletbdrm` might also work but is untested here.
- Your repo changes are **uncommitted**; this guide doesn't touch git.

## Panic button (read this first, use it any time)

Touch Bar dead or misbehaving and you want the old setup *now*. Run all of these:

```sh
systemctl --user stop rust-bar                       # stop the bar if it's running as a service
pkill -x rust-bar                                    # ...or if it's a foreground trial
sudo rm -f /etc/systemd/system/tiny-dfr.service.d/rust-bar.conf    # un-block tiny-dfr (step 5)
sudo systemctl daemon-reload
sudo systemctl start tiny-dfr
```

The drop-in removal is the important part: with step 5 in place, `systemctl start tiny-dfr` alone
silently does nothing (its start condition is "helper not installed"). For popups before the next
login, run `swaymsg exec mako` (not a bare `mako &`: that dies with the terminal).

---

## Step 0: Preflight and backup

```sh
cd ~/Code/t2-rust-bar
pacman -Q tiny-dfr acl rustup          # all three must be listed
lsmod | grep appletbdrm                # the driver is loaded
ls -l /dev/uinput                      # exists (crw-rw---- root input): the helper runs as root
systemctl is-active tiny-dfr           # "active": this is the daemon we'll replace
swaymsg -t get_workspaces | jq length  # sway IPC works from this shell
cp ~/.config/sway/config ~/.config/sway/config.pre-rust-bar
```

**Check:** the `cp` leaves `~/.config/sway/config.pre-rust-bar`; every command above succeeded.
The backup is a snapshot of *now*; later edits to that file aren't in it, so step 7's undo is done
by hand, with the backup only as a reference for `diff`.
**Undo:** nothing changed yet (only the backup file; `rm` it whenever).

## Step 1: Build

```sh
cargo build --release
```

**Check:** `ls -l target/release/rust-bar target/release/rust-bar-keyd` shows both binaries.
**Undo:** `cargo clean` (or just don't install them).

## Step 1b: Dry trial (no persistent changes, no root files)

Proves the bar draws on this machine before anything is installed. Everything here is undone by
Ctrl-C plus one command, and the ACL disappears on reboot. Without the key helper (steps 3+), the
Fn/Cmd layers and the key buttons are off; that's expected here.

```sh
card=/dev/dri/$(for d in /sys/class/drm/card[0-9]*; do [ "$(basename "$(readlink -f "$d/device/driver")")" = appletbdrm ] && basename "$d"; done || true)
ev=/dev/input/$(for d in /sys/class/input/event*; do [ "$(cat "$d/device/name" 2>/dev/null)" = "Apple Inc. Touch Bar Display Touchpad" ] && basename "$d"; done || true)
echo "$card $ev"                        # this machine: /dev/dri/card2 /dev/input/event15; look up, don't hardcode
sudo systemctl stop tiny-dfr            # a manual stop isn't auto-restarted; the bar goes dark
echo "ACL spec: u:$(id -un):rw"           # must show your login name and end in :rw
sudo setfacl -m "u:$(id -un):rw" "$card" "$ev"   # temporary: gone at reboot (zsh: never write $var:rw, use $(...) or ${var})
pkill -x mako                           # let the bar claim notifications (stopped, not removed)
./target/release/rust-bar
```

**Check:** workspace buttons appear and follow sway focus; tapping one switches workspace;
`notify-send hi` (second terminal) plays an effect on the bar instead of a mako popup. If the
echo line prints a bare `/dev/dri/` or `/dev/input/`, the lookup failed: stop and don't continue.
**Undo:** Ctrl-C, then
```sh
sudo systemctl start tiny-dfr
swaymsg exec mako
sudo setfacl -x "u:$(id -un)" "$card" "$ev"   # optional; a reboot clears it anyway
```
If the trial fails, don't go on; the later steps only add root-owned files on top of this.

## Step 2: Device-access rule (udev ACL)

Lets your user open the bar's DRM node and touch input so the bar itself runs unprivileged.

```sh
sed "s/@USER@/$(id -un)/g" dist/80-rust-bar.rules.in | sudo tee /etc/udev/rules.d/80-rust-bar.rules
sudo udevadm control --reload
```

Apply it to **only the Touch Bar's devices** (the installer triggers every DRM/input device,
including your GPUs, which makes sway rescan outputs; this avoids that). First find the nodes:

```sh
for d in /sys/class/drm/card[0-9]*; do
  [ "$(basename "$(readlink -f "$d/device/driver")")" = appletbdrm ] && echo "card:  $d"
done
for d in /sys/class/input/event*; do
  [ "$(cat "$d/device/name" 2>/dev/null)" = "Apple Inc. Touch Bar Display Touchpad" ] && echo "event: $d"
done
```

On this machine that's `/sys/class/drm/card2` and `/sys/class/input/event15`. Then, with the two
paths you got:

```sh
sudo udevadm trigger --action=change /sys/class/drm/card2 /sys/class/input/event15
sudo udevadm settle
```

**Check:**
```sh
getfacl -p /dev/dri/card2 /dev/input/event15 | grep -E 'file|user:'
```
Both files must list `user:<you>:rw-` (before this step they list no named user). The rule file
content: `cat /etc/udev/rules.d/80-rust-bar.rules` shows your username substituted.
**Undo:**
```sh
sudo rm /etc/udev/rules.d/80-rust-bar.rules && sudo udevadm control --reload
sudo setfacl -x "u:$(id -un)" /dev/dri/card2 /dev/input/event15   # or just reboot: ACLs are per-boot
```

## Step 3: Key helper (root)

A small root service that reports Fn/Cmd up/down (never which other key) and injects an allowlist of
keys (F-keys, volume, brightness, media) for the bar's buttons. It talks only to your user over
`/run/rust-bar/keyd.sock`.

```sh
sudo install -m 755 -o root -g root target/release/rust-bar-keyd /usr/local/bin/rust-bar-keyd
sed "s/@USER@/$(id -un)/" dist/rust-bar-keyd.service.in | sudo tee /etc/systemd/system/rust-bar-keyd.service
sudo systemctl daemon-reload
sudo systemctl enable --now rust-bar-keyd
```

Do **not** do step 5 yet: the bar isn't proven. (Installing the binary here doesn't affect tiny-dfr
until step 5 adds the drop-in.)

**Check:**
```sh
systemctl is-active rust-bar-keyd          # active
ls -l /run/rust-bar/keyd.sock              # srw------- owned by you
journalctl -u rust-bar-keyd -b --no-pager | tail   # no "no keyboard found"
```
A "no keyboard found; exiting so systemd retries" loop means the helper can't see your keyboards:
stop here and read the journal.
**Undo:**
```sh
sudo systemctl disable --now rust-bar-keyd
sudo rm /etc/systemd/system/rust-bar-keyd.service /usr/local/bin/rust-bar-keyd
sudo systemctl daemon-reload
```

## Step 4: Foreground trial (nothing persistent)

Run the bar by hand, with Ctrl-C as your safety. In **one terminal**:

```sh
sudo systemctl stop tiny-dfr     # bar goes dark: tiny-dfr gave up the display
pkill -x mako                    # let the bar claim notifications (mako is just stopped, not removed)
cd ~/Code/t2-rust-bar && ./target/release/rust-bar
```

(Step 3 is installed but step 5 isn't, so `tiny-dfr` is merely stopped, not blocked. It was started
by udev at boot and won't come back on its own, unless a udev "change" event hits the Touch Bar
input device, e.g. a replug or resume. If the bar flips back to tiny-dfr's function row mid-trial,
run `sudo systemctl stop tiny-dfr` again and restart the bar.)

**Check, on the bar itself:**
- Workspace buttons for 1–4 (focused one lit). Tap one: sway should switch. Switch workspaces from
  the keyboard: the lit button follows.
- Brightness/volume keys on the bar work. These go through the helper, and your sway `XF86*`
  bindings (`wpctl`, `brightnessctl`) do the real work.
- Hold Fn: F1–F12 layer appears. (This is the unconfirmed kanata passthrough. If it doesn't appear,
  see "Debugging the Fn layer" below; the rest still works.)
- `notify-send -a test "Hello" "from the bar"` in a second terminal: effect plays on the bar, tap
  to dismiss. It should *not* show as a mako popup.
- Tap Cmd-layer buttons if you can reach that layer (see the kanata caveat above).
- Log lines in the foreground terminal: anything like `sway IPC:` or `key helper not running` is a
  clue. A `Permission denied` opening the display means step 2's ACL didn't apply.

**Undo (the trial):** Ctrl-C in that terminal, then

```sh
sudo systemctl start tiny-dfr    # works: nothing blocks it yet
swaymsg exec mako                # popups back (or start it however you normally do)
```

Stopping at this point means steps 2–3 are installed but dormant. If the trial was bad and you
don't want to retry, also run the Undo blocks for steps 3 and 2.

### Debugging the Fn layer

```sh
sudo pacman -S evtest             # not installed on this machine by default
grep -A4 'Name="kanata"' /proc/bus/input/devices   # find kanata's eventN (event23 on 2026-12-10)
evtest /dev/input/event23         # no sudo: /dev/input/event* is root:input 660 and you're in `input`
```
Press and release Fn: you should see a `KEY_FN` (code 464) event. If nothing shows, kanata isn't
passing Fn through, and the fix is on kanata's side (add Fn to its `defsrc`/layers); Rust Bar can't
see it.

## Step 5: Make it permanent: block tiny-dfr

Only after step 4 passed. This stops the udev rule from starting tiny-dfr at boot/resume/replug,
and keeps it from stealing the display back.

```sh
sudo mkdir -p /etc/systemd/system/tiny-dfr.service.d
printf '[Unit]\n# Disabled while Rust Bar is installed.\nConditionPathExists=!/usr/local/bin/rust-bar-keyd\n' \
  | sudo tee /etc/systemd/system/tiny-dfr.service.d/rust-bar.conf
sudo systemctl daemon-reload
```

**Check:** `systemctl cat tiny-dfr | tail -4` shows the drop-in; then
`sudo systemctl start tiny-dfr; systemctl is-active tiny-dfr` says `inactive` (the start
condition fails; `systemctl status tiny-dfr` should say so), which is correct while
Rust Bar is installed. A plain `systemctl start` without sudo would only ask for polkit
authentication, so it isn't a valid check.
**Undo:**
```sh
sudo rm /etc/systemd/system/tiny-dfr.service.d/rust-bar.conf
sudo systemctl daemon-reload
sudo systemctl start tiny-dfr
```
(`rmdir /etc/systemd/system/tiny-dfr.service.d` afterwards if you like.)

## Step 6: Install the bar as a user service

```sh
mkdir -p ~/.local/bin ~/.config/systemd/user
install -m 755 target/release/rust-bar ~/.local/bin/rust-bar
install -m 644 dist/rust-bar.service ~/.config/systemd/user/rust-bar.service
systemctl --user daemon-reload
```

The unit has no `[Install]` section on purpose: sway starts it (step 7), so every login gets that
session's fresh `WAYLAND_DISPLAY`/`SWAYSOCK`. Start it now for this session:

```sh
systemctl --user import-environment WAYLAND_DISPLAY SWAYSOCK
systemctl --user restart rust-bar
```

**Check:** `systemctl --user is-active rust-bar` is `active`; the bar is lit;
`journalctl --user -u rust-bar -b --no-pager | tail` has no errors.
**Undo:**
```sh
systemctl --user stop rust-bar
rm ~/.config/systemd/user/rust-bar.service ~/.local/bin/rust-bar
systemctl --user daemon-reload
```

## Step 7: Start at login (sway config)

Edit `~/.config/sway/config` (the backup is `config.pre-rust-bar`):

1. Comment out or delete the `exec mako` line (currently around line 272, under the "Notifinav"
   comment). If it stays, mako starts first at login and the bar queues behind it, so notifications
   would show as mako popups, not on the bar.
2. Add, near your other autostart lines:

   ```
   exec systemctl --user import-environment WAYLAND_DISPLAY SWAYSOCK && systemctl --user restart rust-bar.service
   ```

   Keep it a plain `exec` (not `exec_always`): `exec_always` would restart the bar on every
   `swaymsg reload`.

Don't reload sway to test this; it only runs at login. Log out and back in (or reboot).

**Check after next login:** `systemctl --user is-active rust-bar` → `active`;
`busctl --user status org.freedesktop.Notifications | grep -E '^(Comm|Exe)='` → `Comm=rust-bar`
(not `mako`); the bar is lit; `notify-send hi` shows on the bar.
**Undo:** revert the two edits by hand (put `exec mako` back, delete the `exec systemctl --user
import-environment ... restart rust-bar.service` line); that keeps every other change you've made
to the file since step 0. To see exactly what differs from the step-0 snapshot first:
```sh
diff ~/.config/sway/config.pre-rust-bar ~/.config/sway/config
```
Only restore the snapshot wholesale (`cp ~/.config/sway/config.pre-rust-bar ~/.config/sway/config`)
if that diff shows nothing but those two edits; otherwise you'd discard your other changes. Then log
out and in.

---

## Using it

- **Config:** `~/.config/rust-bar/config.toml`, created with defaults on first run. **Saved changes
  apply immediately.** Layers (`main`, `fn` while Fn is held, `meta` while Cmd is held) are lists of
  widgets: `desktops` (your sway workspaces), `keys`, `media`, `flex`, `stats`, `battery`,
  `shortcuts`, `spacer`. See README.md for every option.
- **Cmd-layer buttons** run a shell command or a sway command:
  ```toml
  [[shortcuts]]
  label = "Terminal"
  run = "foot"

  [[shortcuts]]
  label = "Close window"
  sway = "kill"            # anything `swaymsg` accepts
  color = "#a03030"
  ```
- **Flex zone**: from any script, `rust-bar flex build --text "compiling" --progress 0.4`, and
  `rust-bar flex build --clear` to remove. (`rust-bar` is in `~/.local/bin`; make sure that's in
  your `PATH`.)
- **Capture:** `rust-bar screenshot bar.png`, `rust-bar record 5 bar.gif`.
- **Demo:** `bash dist/demo.sh` plays every notification effect, then workspace hops and a streak.
  (It briefly creates and leaves an empty workspace; sway removes it.)
- **Notifications:** timeout comes from mako's global `default-timeout` in
  `~/.config/mako/config` (read once at start; restart the bar to pick up a change). mako's
  `[urgency=critical]` section is ignored: critical notifications stay until dismissed.
- **Logs:** `journalctl --user -u rust-bar -f` and `journalctl -u rust-bar-keyd -f`.
- **After resume from sleep:** kanata restarts after resume (your `kanata-resume.service`); the
  helper notices the lost device, exits and systemd restarts it within a second.
- **Updating after a `git pull`:** repeat step 1, then
  `sudo install -m 755 -o root -g root target/release/rust-bar-keyd /usr/local/bin/rust-bar-keyd && sudo systemctl restart rust-bar-keyd`
  and `install -m 755 target/release/rust-bar ~/.local/bin/rust-bar && systemctl --user restart rust-bar`.

## Full revert (back to tiny-dfr + mako)

Run in this order (each line is the Undo of the step with that number; skip lines for steps you
never did):

```sh
# 7: sway config: hand-revert the two rust-bar edits (see step 7's Undo; do NOT blindly cp the
# step-0 snapshot over the file, it discards any config edits made since). Log out/in afterwards.
diff ~/.config/sway/config.pre-rust-bar ~/.config/sway/config

# 6: the bar
systemctl --user stop rust-bar
rm -f ~/.config/systemd/user/rust-bar.service ~/.local/bin/rust-bar
systemctl --user daemon-reload

# 5: un-block tiny-dfr (do this BEFORE trying to start it)
sudo rm -f /etc/systemd/system/tiny-dfr.service.d/rust-bar.conf
sudo systemctl daemon-reload

# 3: helper
sudo systemctl disable --now rust-bar-keyd
sudo rm -f /etc/systemd/system/rust-bar-keyd.service /usr/local/bin/rust-bar-keyd
sudo systemctl daemon-reload

# 2: ACL rule
sudo rm -f /etc/udev/rules.d/80-rust-bar.rules && sudo udevadm control --reload

# give the bar and notifications back
sudo systemctl start tiny-dfr
swaymsg exec mako
```

`dist/install.sh --uninstall` does the same removals in one go.

**Check:** `systemctl is-active tiny-dfr` → `active` and the bar shows tiny-dfr's function row;
`busctl --user status org.freedesktop.Notifications | grep Comm=` → `Comm=mako`; and nothing is
left behind:

```sh
ls /etc/systemd/system/rust-bar* /etc/systemd/system/tiny-dfr.service.d \
   /etc/udev/rules.d/80-rust-bar.rules /usr/local/bin/rust-bar-keyd ~/.local/bin/rust-bar 2>&1
```
Every line should say "No such file".

Your config in `~/.config/rust-bar/` is left in place (delete it if you want a clean slate), and
`~/.config/sway/config.pre-rust-bar` can be removed once you're happy.

## What to know if something fails

| Symptom | Likely cause | Where to look |
|---|---|---|
| `opening the Touch Bar display: Permission denied` | step 2 ACL not applied | `getfacl -p /dev/dri/card2` |
| Bar dark, tiny-dfr won't start | step 5 drop-in is in place (by design) | remove it: Panic button |
| No Fn/Cmd layers, buttons dead | helper down, or can't see keyboards | `journalctl -u rust-bar-keyd` |
| Notifications still pop up as mako | mako running or started first | `pkill -x mako`; check step 7 edit 1 |
| `sway IPC: SWAYSOCK not set` | service started without sway's env | the step 7 `exec` line, run in-session |
| Bar garbled/frozen | firmware wedge | reboot |
