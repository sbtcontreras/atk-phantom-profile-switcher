<div align="center">

<img src="assets/icon.svg" alt="Phantom Switch icon: a ghost shaped like a mouse" width="112">

# Phantom Switch

**Your ATK Phantom's profiles, one click from the clock.**

[![Release](https://img.shields.io/github/v/release/sbtcontreras/atk-phantom-profile-switcher?include_prereleases&label=release&color=cca35c)](https://github.com/sbtcontreras/atk-phantom-profile-switcher/releases)
[![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%C2%B7%2011-0078d4)](#compatibility)
[![MIT license](https://img.shields.io/badge/license-MIT-22c55e)](LICENSE)

<br>

<img src="assets/preview.svg" alt="The on-screen notice after switching to profile 2, and the tray menu with the four profiles" width="100%">

<sub>Illustration of the on-screen notice and the tray menu.</sub>

</div>

---

The ATK Phantom Ultimate keeps four profiles in its own memory — DPI, polling rate, sensor mode,
buttons — but moving between them means opening ATK HUB in a browser. **Phantom Switch** lives next
to the Windows clock and does it in one click: from your everyday profile to your competitive one
and back, with nothing to open, nothing to install, and nothing in the way of your mouse.

## Features

- **One click to switch.** The tray icon shows the active profile's number in its own color; a
  click takes you back to the profile you used before.
- **A notice where you are looking.** Each switch shows a small panel at the bottom of your screen
  with the profile, its polling rate, DPI and sensor mode — over games in borderless windows too.
- **Everything at a glance.** The menu shows how the mouse is connected, its battery and what each
  profile has, read from the mouse itself.
- **Warns you before the battery runs out**, below 15% and again below 5%.
- **At home in Windows.** Sharp at any display scaling, dark when Windows is dark, usable from the
  keyboard, in English or Spanish (it follows Windows' language).
- **Starts with Windows** if you want it to, with ATK HUB a click away.
- **Updates itself when you ask.** When a new version is out, its menu offers it; one click
  downloads it, checks that it is signed by Phantom Switch and restarts into it.

## Download

Get **`PhantomSwitch.exe`** from the [latest release](https://github.com/sbtcontreras/atk-phantom-profile-switcher/releases/latest)
and run it. It is a single file of about 400 KB: no installer, nothing written beside it.

> The first time, Windows may say "Windows protected your PC" because the app is not signed.
> Choose **More info › Run anyway**. Every release is built by GitHub from this very code, and each
> `.exe` is published with its SHA-256.

## Usage

Set up your profiles in [ATK HUB](https://hub.atk.pro/) as usual; Phantom Switch moves between them.

| | |
|---|---|
| **Click** the icon | Back to the profile you used before; the first time, it alternates between 1 and 2. |
| **Right-click** | The menu: connection and battery, the four profiles with what each one has, **Open ATK HUB**, **Show a notice when switching**, **Start with Windows** and **Exit**. When a new version is out, **Update to version X.Y.Z** comes first among them. |
| **Keyboard** | <kbd>Win</kbd> + <kbd>B</kbd> reaches the tray; <kbd>Enter</kbd> switches and the menu key opens the menu. |

The menu reads the mouse as it opens:

```text
Wireless · battery 90%
──────────────────────────────────────────────────────
  [1]  Profile 1      1000 Hz · 1600 DPI · basic sensor
● [2]  Profile 2      4000 Hz · 1600 DPI · competitive sensor
  [3]  Profile 3
  [4]  Profile 4
──────────────────────────────────────────────────────
       Open ATK HUB
       Show a notice when switching
       Start with Windows
       Exit
```

The active profile is read on the spot; the others show what they had the last time they were
active.

To update, choose **Update to version X.Y.Z** in the menu. Phantom Switch downloads the new
`PhantomSwitch.exe` and its signature from the release, installs it only if the signature is
Phantom Switch's own, and puts it in place of the old one, which it then restarts into; your
choices are kept, and **Start with Windows** keeps working. If it cannot update itself there (in a
folder it cannot write to, say), it opens the release's page: download the new
`PhantomSwitch.exe` and put it in place of the old one.

## Light by design

Phantom Switch is built to go unnoticed.

- **It never listens to your mouse or keyboard.** It sits nowhere between your mouse and your
  games: at 8000 Hz, every movement reaches Windows as if the app were not there.
- **At rest it does nothing.** Zero CPU and about 2 MB of memory. The notice only animates while it
  is on screen.
- **It talks to the mouse only when needed:** once at start, when you use the icon, when a device
  is plugged in or out, and, through the receiver, every 15 minutes to check the battery (or
  whether a mouse that was asleep answers now).
- **It asks GitHub for the latest version once a day at most**: a single request for the number
  of the latest release, on a thread that ends with it (without a connection, it tries again an
  hour later). Nothing else is sent, and nothing is downloaded until you choose to update; then
  only a release signed with Phantom Switch's key is installed.
- **It never touches your settings.** It reads, and its only write is the one ATK HUB makes to
  switch profiles. Each request is sent once, never two switches at a time, and the active profile
  is never rewritten.

> Use ATK HUB or Phantom Switch, not both at once: the receiver serves one request at a time, so
> answers would get lost.

## Compatibility

- **ATK Phantom Ultimate** with BITMOUSE firmware, wired or through its 8K receiver. That is the
  tested model; other ATK mice with the same firmware may work through their receivers.
- **Windows 10 (1903 or later) and Windows 11.** No administrator rights needed.

## How it works

Phantom Switch talks to the mouse over HID with the same requests as ATK HUB's web app, read from
its public code. The protocol is documented in [`src/device/protocol.rs`](src/device/protocol.rs)
and tested against real answers from the mouse, but for `37` and `190`, which its newest firmware
added:

| Command | Purpose |
|---:|---|
| `9` | Active profile and its polling rate |
| `10` | Activate a profile |
| `7` · `15` | Battery · whether it is charging |
| `23` | Read the active profile's memory: DPI table and sensor mode |
| `37` | Read the sensor mode, from firmware 1.1.8 |
| `177` | The mouse's features |
| `190` | Read whether ApexShark Sync is on, from firmware 1.1.9 |

It is written in Rust; its one dependency is [`windows-sys`](https://crates.io/crates/windows-sys),
the bindings to the Windows API (an update's signature is checked with Windows' own cryptography):

```text
src/
├── device/      the mouse: its protocol (no I/O, tested) and Windows' HID I/O
├── worker.rs    the thread that talks to the mouse; the interface never waits on it
├── app.rs       the interface and what is known of the mouse
├── tray.rs      the icon next to the clock
├── menu.rs      its menu
├── overlay.rs   the on-screen notice
├── badge.rs     the badge that stands for each profile
├── paint.rs     drawing: shapes, text, icons and bitmaps
├── settings.rs  what you choose, in the registry (registry.rs)
├── update/      whether a new version is out, and installing it once its signature checks out
└── …            texts in two languages, Windows' theme, Windows helpers
assets/          the icon and manifest build.rs puts in the .exe, and the README's pictures
tools/icon/      draws the icon
tools/sign/      signs releases
```

## Building

With [Rust](https://rustup.rs) on Windows (rustup installs the version
[`rust-toolchain.toml`](rust-toolchain.toml) pins):

```bash
cargo build --release
```

From Linux or WSL, with [`cargo-xwin`](https://github.com/rust-cross/cargo-xwin):
`cargo xwin build --release`. The executable lands in `target/x86_64-pc-windows-msvc/release/`.

The icon is drawn in code, in [`tools/icon`](tools/icon/src/main.rs): after changing it, run
`cargo run -p icon` (from Linux, add `--target x86_64-unknown-linux-gnu`) to write `assets/icon.ico`, `assets/icon.svg` and the illustration's icon again. CI checks they
are up to date.

Releases publish themselves: pushing a `vX.Y.Z` tag runs the tests, builds the app, signs it and
uploads it to Releases with its signature and that version's section of the
[changelog](CHANGELOG.md) as its notes. The app offers only stable releases: `0.x` tags are
published as pre-releases, which it never offers.

The signature is ECDSA P-256, made by [`tools/sign`](tools/sign/src/main.rs) with the repository's
secret `PHANTOM_SIGNING_KEY`; the app carries the public key, `assets/release-key.pub`, and installs
nothing it does not verify. The key is made once, with `cargo run -p sign -- keygen > key.txt`
(from Linux, add `--target x86_64-unknown-linux-gnu`): it writes the public key and prints the
private one, to set as the secret and keep somewhere safe. Without it, the copies already
installed can no longer update themselves.

## License

[MIT](LICENSE). Phantom Switch is an independent project, not affiliated with ATK.
