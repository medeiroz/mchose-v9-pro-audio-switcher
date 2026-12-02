# MCHOSE V9 PRO Audio Switcher

**English** · [Português](README.pt-BR.md)

A Windows tray app that switches the speaker and the microphone when the **MCHOSE V9 PRO** headset
turns on or off.

The USB receiver stays plugged in, so Windows keeps showing the headset as available even when it is
off. The app listens to the receiver and switches the default devices for you.

> Independent project, not affiliated with MCHOSE. Made and tested only with the **V9 PRO**
> (receiver `VID_291D&PID_385D`); other models are not recognized.

The app and its installer follow the Windows display language: Portuguese when Windows is in
Portuguese, English otherwise.

## Install

1. Download `MchoseAudioSwitcher-Setup-<version>.exe` from the
   [latest release](https://github.com/medeiroz/mchose-v9-pro-audio-switcher/releases/latest).
2. Run it. It does not ask for administrator rights.

The installer is not signed: if Windows shows the SmartScreen warning, click "More info" and then
"Run anyway".

To update by hand, install the new version over the old one (the app can also do it, see
[Updates](#updates)). To remove it, use "Installed apps" in Windows;
your settings stay in `%APPDATA%\mchose-v9-pro-audio-switcher`.

## Use

The color of the tray icon, repeated in the window, tells the state of the headset:

| Color | Headset |
|---|---|
| **Red** | Off |
| **Green** | On, battery above 50% or not yet reported |
| **Blue** | On, battery at 50% or less |
| **Yellow** | On, battery at 20% or less |
| **Gray** | Unknown: no receiver, or no signal from it yet |

Hover over the icon to see the battery level.

| Action | Result |
|---|---|
| Click the icon | Opens the window |
| Right-click | **Open** · **Automatic switching** · **Quit** |

In the window:

- **Automatic switching:** turns switching on and off.
- **With the headset off, use:** for the **Speaker** and for the **Microphone**, either
  **What was in use before** (the default) or a specific device.
- **Start with Windows**. It is the same switch as in Task Manager's startup apps: turn it off there
  and the box is unchecked; check the box and it is on there again.

The window opens in the bottom right corner of the screen. Once you drag it somewhere else, it opens
where you left it.

When the headset turns on, it becomes the default device. When it turns off, only the roles where it
was the default are switched: whatever you picked by hand stays as it is.

## Updates

Two boxes in the window:

- **Check for updates** (on by default): about 5 minutes after the app opens, and then once a day,
  it asks GitHub for the latest release. When there is a newer version and the second box is
  unchecked, a popup offers **Update now** or **Later**; "Later" asks again the next day.
- **Update automatically** (on by default, and only available while the first box is checked):
  no popup. The app downloads the installer, installs it in the background and reopens itself; the
  tray icon disappears for a few seconds.

The window also shows the installed version (so does the tray icon's menu), with a **Check now** button that asks GitHub right
away, whatever the two boxes say. It always answers in a window: the offer, "you already have the
latest version", or why the check failed. It never installs on its own. A build made locally has no
version number to compare, so it shows "(dev)" and no button.

Either way, the downloaded installer is checked against the SHA-256 digest that GitHub publishes
with the release, and it is not run if the two differ. A release without that digest is never
installed automatically: the popup offers its download page instead.

As with the manual install, the installer is not signed. A check that fails (no network, for
example) is tried again an hour later, up to three attempts a day.

## Footprint

The tray process uses about 2 MB of private memory and no CPU while idle: it sleeps until the
receiver, Windows or you do something. The window is a second process that exists only while it is
open.

## How it works

The app reads the receiver's `MI_00&COL05` HID channel (64-byte reports):

| Report starts with | Meaning |
|---|---|
| `55-11-01` | headset turned on |
| `55-65-<battery>-<status>` | on, with the battery level as a percentage |
| `55-65-00` or status `1A` | off |

Reports arrive only when something changes. To learn the state on connection, the app sends the same
battery query as the vendor's app (`55-65-01`); three unanswered queries mean the headset is off. The
query is sent again when the PC resumes from sleep and when you open the window or hover over the
icon. Nothing else is ever written to the receiver.

Changing the default device relies on the Windows `IPolicyConfig` interface, which is undocumented.

Files in `%APPDATA%\mchose-v9-pro-audio-switcher`: `settings.json` (your choices), `memory.json`
(devices used before), `status.json` (current state), `window.json` (where you left the window),
`update.json` (when updates were last checked) and `app.log` (signals, switches and updates).

## Build

Requires Rust on Windows.

```powershell
cargo test
cargo build --release
./installer/build.ps1            # installer; requires PowerShell 7 and Inno Setup 6
```

Tests that need the receiver plugged in:

```powershell
cargo test -- --ignored reader_learns_the_state lists_headset
```

With the GNU toolchain (`x86_64-pc-windows-gnu`), if Rust cannot find the MinGW tools, point to them
in `.cargo/config.toml` (a local file, kept out of Git):

```toml
[target.x86_64-pc-windows-gnu]
rustflags = ["-Cdlltool=C:/path/to/mingw64/bin/dlltool.exe"]

[env]
WINDRES = "C:/path/to/mingw64/bin/windres.exe"
AR = "C:/path/to/mingw64/bin/ar.exe"
```

Without `windres`, the locally built `.exe` has no icon and no version information.

The icon is drawn in `src/icon.rs`; after changing it, run
`cargo test write_app_icon -- --ignored` to update `assets/app.ico`.

Receiver diagnostics (turn the headset off and on during the 60 seconds):

```powershell
pwsh -NoProfile -File .\escutar-receptor.ps1 -Seconds 60
```

## Releasing

Every push to `main` that changes more than documentation publishes the release
`v<major.minor>.<number>`, with `major.minor` taken from `Cargo.toml` and the number increasing on its
own. To go from 0.1 to 0.2, change the version in `Cargo.toml`. There is no need to create tags by
hand.

## License

[MIT](LICENSE). The window uses the [Slint](https://slint.dev) library:

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
