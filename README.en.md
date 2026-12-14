<div align="center">

# Void Of Voltage

**Every peripheral battery, right on the taskbar. Read-only, no admin, no service, zero telemetry.**

[Demo](#demo) · [Capabilities](#capabilities) · [Details](#details) · [Quick start](#quick-start) · [Build from source](#build-from-source) · [Docs](#documentation-map) · [Privacy & security](#privacy-and-security) · [License](#license) · [中文](README.md)

![release](https://img.shields.io/github/v/release/Ysto1oarX/VOV?label=release&color=FF002C)
![platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-2563EB)
![stack](https://img.shields.io/badge/Tauri%202-Rust-4F46E5)
![license](https://img.shields.io/badge/license-GPL--3.0--only-007EC6)
![readonly](https://img.shields.io/badge/read--only-no%20device%20writes-37D67A)
![telemetry](https://img.shields.io/badge/telemetry-zero-37D67A)

<img src="assets/readme/hero.png" width="100%" alt="VOV three skins: VOID, AURORA and PORCELAIN device pages">

<sub>VOID / AURORA / PORCELAIN: one device truth, three structures, not three recolors. 150%, real windows.</sub>

</div>

---

## What it is

VOV puts the battery level of your mouse, keyboard, headset and controller where you already look: the taskbar, the notification area, a desktop widget, and a panel that opens in place.

It only sends query reports. It never writes lighting, DPI, polling rate or macros. It installs no service and no driver, asks for no administrator rights, ships zero telemetry, and stays offline except for the update check you allow.

| Surface | What you see | How the three skins differ |
| --- | --- | --- |
| **Taskbar band** | Up to four devices, four forms, left or right side | Slots, figures, brand marks, dividers, rings and ticks are redrawn per skin |
| **Notification area** | App icon plus per-device icons; tooltip reads name · level · state | Three frames for the device icons: bare / thin ring / double rule |
| **Panel** | Search, pin, rename, hide, per-device surface switches | Instrument column / glass cards / paper receipt |
| **Desktop widget** | Six forms, three sizes, four anchors, pet and charge motion | The same form gets three materials and typographies |

Four rules run through every surface: **no reading shows —, never 0%**; **queries only, no device writes**; **zero frames at rest**; **never takes focus, never enters Alt+Tab**.

## Demo

<img src="assets/readme/demo.gif" width="100%" alt="Three skins: device page, appearance (taskbar form), widget">

<sub>Three skins × device page / appearance / widget, all captured from real windows. No composited UI.</sub>

## Capabilities

| Capability | What it does |
| --- | --- |
| **Four taskbar forms** | Icon + figure, capsule, ring, dial; each skin has its own size and drawing, and the strip drops devices instead of clipping |
| **Avoidance and fullscreen** | Centre and left alignment read the real app button group; fullscreen, third-party docks and auto-hide each have a defined resting place |
| **Three tray icon sets** | Brand mark as the progress bar, three level colours, charge bolt; white ink on a dark taskbar, dark ink on a light one |
| **Three panel structures** | Instrument column / card grid / paper receipt, over one set of search, pin, rename, hide and surface switches |
| **Six widget forms** | Multi-device, ring, squircle, capsule, classic battery, light digits; S / M / L sizes, four anchors |
| **Real read paths** | ASUS Omni, ASUS Bluetooth vendor GATT, XIBERIA T7 / T7 GT, Logitech HID++ 2.0, Windows Bluetooth battery; query only, never write |
| **Six states** | OK / low / charging / full / asleep / unknown, plus connecting and unplugged |
| **Eight settings pages** | Devices / appearance / widget / alerts / reading / general / statistics / about; every change is written immediately |
| **Follows Windows light and dark** | The taskbar band and tray icons switch ink live; panels and settings keep their own skin |
| **Bilingual and accessible** | One i18n set; Esc closes, focus wraps, reduced motion has two channels, aria and title are hydrated |

Layering, startup and performance numbers live in [ARCHITECTURE.md](ARCHITECTURE.md); per-item evidence and acceptance in [VERIFICATION.md](VERIFICATION.md).

## Three skins

<img src="assets/readme/panels.png" width="100%" alt="Three panels: VOID, AURORA and PORCELAIN">

<sub>Same devices, same moment, same 150% scale. Width, grouping, figures and dividers differ.</sub>

- **VOID · dark workbench**: a 01–08 index rail, monospaced figures, small caps labels, 2px red ticks; the panel is a single instrument column where pin and hide appear on hover.
- **AURORA · light glass**: two columns of cards, hairline borders, soft shadows, no hard dividers; blue only in rings, the star and the charge slot.
- **PORCELAIN · paper receipt**: paper white, serif figures, double rule, dotted dividers, a torn edge; it reads like a freshly printed battery slip.

> The three skins share one device truth and one set of surface rules. Switching a skin only swaps the document: no new window, no shift, no white flash, and the current section is kept.

## Details

<details>
<summary><b>Icon + figure: type watermark and sleep</b></summary>

<img src="assets/readme/chips.png" width="100%" alt="Taskbar chips across three skins: type watermark, sleep ring, charge bolt, full tick">

<sub>1:1 crops from real 150% windows; the magnified row is NEAREST 3×. From the left: a sleeping mouse at 85%, a sleeping keyboard at 77%, a full headset at 100%.</sub>

A chip is not an icon plus a percentage. The brand mark sits left, the figure in the middle, and behind the figure sits a 21px device-type outline — one each for mouse, keyboard, headset and controller, 17% ink, right end only. A logo and an outline at the same size would tangle, so the type hint steps behind the figure: read the type, then the number.

Sleep is a first-class state, not "no reading": decoration drops to 38%, the figure keeps the last real reading, and a 4px hollow ring lights up top-left. Full draws a tick, charging draws a bolt, and only a missing reading shows —. Three skins draw it in three typographies: VOID monospaced with a 2.5px rule, AURORA light with a 1px arc, PORCELAIN serif with a 1px ink line. Watermark, ring, bolt and tick are absolutely positioned and never change the slot width.

</details>

<details>
<summary><b>Notification area</b></summary>

<img src="assets/readme/tray-icons.png" width="72%" alt="24px tray device icons across three skins">

<img src="assets/readme/brand-marks.png" width="100%" alt="Brand marks in dark and light taskbars with four level colours">

<sub>Real 24px icons exported from a running VOV with `--dump-icons`; magnified NEAREST 2×.</sub>

- The app icon is a 24px ghost with a bolt; device icons use the brand mark as the progress bar, in three level colours: red at or below 20%, amber 21–50%, green 51–100%.
- While charging the mark shrinks to 18px and a bolt floats top-right; with no reading only the base is drawn and the tooltip shows —.
- Three frames: bare for VOID, a thin ring for AURORA, a double rule for PORCELAIN; unknown brands get a rounded square with a dash.
- Device icons start in the Windows overflow area and can be pinned per device on settings page 01. The context menu keeps five items: refresh, start with Windows, taskbar side, settings, quit.

</details>

<details>
<summary><b>Brand marks</b></summary>

<img src="assets/readme/brand-marks-list.png" width="100%" alt="All 75 brand marks in dark and light taskbar ink">

<sub>75 brands, one ink set per taskbar theme, every mark taken from the same 24×24 path the product draws.</sub>

- Nine brands use their official simplified mark (Simple Icons, CC0 graphic data): ROG eye, Logitech G, Razer, SteelSeries target, Xbox, PlayStation, Microsoft square, Sennheiser, Poly.
- The other 66 are traced pixel by pixel from official art into 24×24 monochrome vectors: the Switch double Joy-Con, Corsair sails, the Kingston head, the Wooting frame, HHKB, Realforce, IQUNIX, VGN, Finalmouse, Keychron, KZZI, NewMen and more — no hand-drawn approximations.
- Each mark is a single 24×24 path with no background, gradient or embedded bitmap. `assets/brand-svg/` ships three exports: `<id>.svg` (`fill="currentColor"`), `light/` (dark ink) and `dark/` (light ink).
- Band, panel, settings, widget and tray all read the same path: `app/ui/brand-marks.js` is the single source, and `tools/build-band-marks.mjs` / `tools/build-tray-marks.mjs` generate the native table and the tray bitmaps.

</details>

<details>
<summary><b>Panel</b></summary>

- Search with Ctrl+K; pinning has no cap, the newest pin leads, and unpinning returns the row to its place in the device table.
- Rename (32 characters), hide / show again, forget a device; hidden devices stay under "not on the taskbar" instead of disappearing.
- Per-device switches for the tray, taskbar and widget surfaces; online, asleep and hidden groups.
- Close by clicking outside, by Esc, or with the panel close button. Pinning only changes the panel list; the band and the widget keep the device-table order so no two surfaces tell different stories.

</details>

<details>
<summary><b>Desktop widget</b></summary>

<img src="assets/readme/widget-forms.png" width="100%" alt="Six real widget forms in the VOID skin">

<img src="assets/readme/widget-void.png" width="46%" align="right" alt="The VOID multi-device widget on a desktop">

Six forms: multi-device, ring, squircle, capsule, classic battery, light digits; three sizes S / M / L (0.8 / 1 / 1.25), up to four devices.

- Four anchors: free card, centred above the taskbar, right screen edge, top-right floating badge; a fixed anchor cannot be dragged.
- Free dragging snaps to an 8px grid, is clamped to the work area and springs back past the edge; the position survives a restart.
- Lock, click-through and charge motion switches; four built-in pixel pets that follow the main device state, or bring your own PNG / GIF / WebP / JPEG (up to 4 MB).
- Transparent, borderless, never takes focus, never enters Alt+Tab; zero frames at rest.

</details>

<details>
<summary><b>Settings, wizard and alerts</b></summary>

| Surface | Detail |
| --- | --- |
| **Eight settings pages** | Devices / appearance / widget / alerts / reading / general / statistics / about; each skin has its own structure, the window is always 1120×780 |
| **Device wizard** | Pick the device, pick a method (estimate / capture / AI), verify; estimates are marked as such and a real reading overrides them |
| **Alerts** | Low, full and charging each have their own switch and six hours of memory across restarts; copy states the fact and the next step, no emoji |
| **Hover label** | Name · level · state in three skins and three inks; a native popup that appears while the pointer rests on a chip |

</details>

<details>
<summary><b>Reading devices</b></summary>

Every read path lives in Rust, so protocol parsing is unit-tested without hardware. Query reports only, never writes.

| Path | Transport | Query and parsing |
| --- | --- | --- |
| **ASUS Omni** | ROG Strix Flare X / Gladius III AP, 2.4G, `0xFF00` keyboard and `0xFF01` mouse | 14-byte vendor report, paired PID `0x1C25` / `0x1A72`; must be read with `FILE_FLAG_OVERLAPPED` |
| **ASUS Bluetooth vendor GATT** | Bluetooth private service `FFF0` / characteristic `FFF2` | Keyboard `12 01` frame: byte[5] / byte[10] level, byte[8] charge bit; mouse `12 07` frame: byte[4] level, byte[9] charge bit |
| **XIBERIA T7** | 36F9:F008, `0xFF00` | `55 65 00`, 300 ms timeout, byte[3] is the level |
| **XIBERIA T7 GT** | 36F9:F009, `0xFF90` | `55 10 01 00`, 900 ms timeout, byte[7] is the level; an empty link-down reply means it sits on the dock or a cable |
| **Logitech HID++ 2.0** | `0x1000` / `0x1001` / `0x1004` | Byte-level parsing with unit tests |
| **Windows Bluetooth battery** | Standard battery property `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}` | Only devices with a HID or audio profile, or a peripheral-looking name; phones never appear |

Cadence: 1 / 5 / 15 / 30 minutes normally, one minute while charging, doubled when everything sleeps; the two ASUS channels are polled separately (500 ms while someone types, 2 s when idle); a HID arrival or removal is read at once, then followed up at 0 / 250 / 700 / 1500 / 3500 / 7000 ms.

<img src="assets/readme/status.png" width="100%" alt="VOV state vocabulary: OK, low, charging, full, asleep, connecting, unknown, unplugged">

<sub>State is the context of a reading, not decoration. Without a trustworthy reading the surface shows —, never 0%.</sub>

Charge detection: when a device says it is not charging, that sample leaves charging or full at once; hardware without a charge pin is inferred from a rise of at least one point within six hours over two samples at least 60 seconds apart; a conclusion expires after three minutes without new evidence, and a falling level never produces "charging".

</details>

<details>
<summary><b>Startup and idle cost</b></summary>

The taskbar band is drawn directly with GDI+, so the three skins and four forms are native and no WebView2 sits in the band. After a skin change, a side change, a DPI change or an Explorer restart the last frame is painted first and then updated, and the IME context is detached so no input method injects into a battery-only window.

Startup timeline, memory and idle CPU are measured in [ARCHITECTURE.md](ARCHITECTURE.md#startup-and-performance).

</details>

## Quick start

| Download | Notes |
| --- | --- |
| [VOV portable build](https://github.com/Ysto1oarX/VOV/releases/latest) | Unzip anywhere and run `vov.exe`; no admin, no service, no device writes |

Windows 10 / 11 x64 with the system **WebView2** runtime (bundled with Windows 11, normally present on Windows 10 through Edge).

1. Unzip and run `vov.exe`.
2. The first launch scans connected peripherals; the band and the tray appear.
3. Right-click the tray for settings, or left-click for the panel.
4. Page 01 decides tray / taskbar / widget per device; page 02 picks the form, side and skin.

- One instance only: a second launch exits, so you never get two bands.
- Start with Windows is on the tray menu or page 06; uninstall from Settings → Apps → Void Of Voltage, and `%APPDATA%\VOV` keeps your preferences and device names.
- The installer is not code-signed, so a first run elsewhere may show SmartScreen; choose "Run anyway".

## Build from source

~~~powershell
# working directory: app/src-tauri
cmd /c "E:\sdk-nuget\build-vov.bat build --release"
# output: target/release/vov.exe plus deskband11lib.dll beside it
npx @tauri-apps/cli build --bundles nsis
~~~

- Needs the Rust MSVC toolchain, Visual Studio 2022 C++ build tools and the Windows 10/11 SDK.
- `cargo test --workspace` covers the shell and `vov-core` (`vov-core` does not depend on Tauri and can be tested alone); `node tools/linkage-check.mjs` checks that the three skins, three menus, preferences and i18n stay in sync.
- Data contracts live in `app/data/*.json`, generated from `design/prototypes/core.js` by `tools/extract-data.mjs`; do not edit them by hand.
- Local acceptance hooks: `--boot-trace`, `--settings=<page>`, `--panel=<skin>`, `--widget=<form>`, `--band-align=left|center|right`, `--dump-icons=<dir>`, `--report`.

## Documentation map

| Document | Content |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Layout, module boundaries, the window gate, data flow, startup and performance |
| [VERIFICATION.md](VERIFICATION.md) | Commands, evidence, known differences, acceptance |
| [CHANGELOG.md](CHANGELOG.md) | What a user can notice in each version, plus the release process |
| [SECURITY.md](SECURITY.md) | Reporting, the read-only boundary, update verification |
| [LICENSE](LICENSE) / [TRADEMARK.md](TRADEMARK.md) | GPL-3.0 code license and brand-asset boundary |

## Privacy and security

- **Read-only**: query reports only; no lighting, DPI, polling rate, macro or firmware writes.
- **No admin, no service, no driver**: HID queries run in the current user session; the band attaches to Explorer as a deskband.
- **Zero telemetry**: no analytics, no crash upload, no background requests.
- **One network call**: a single GitHub Release API check at launch (can be turned off) and the manual update download of our own `win64.zip`.
- **Data stays local**: `%APPDATA%\VOV\state.json` holds preferences, device names, hidden and pinned state, logs and alert memory; delete the folder to clear it.
- **Never does**: screenshot, read chats, scan other folders, or write device settings.

Report a security issue to hyx110702@163.com; do not put credentials or private source in a public issue. See [SECURITY.md](SECURITY.md).

## License

Code is released under the [GNU General Public License v3.0](LICENSE), SPDX identifier `GPL-3.0-only`; a modified distribution keeps the license and copyright notices and publishes the corresponding source under the same license.

The name, logo, wordmark, app icon and screenshots are **not covered by the code license** and remain all rights reserved; the GPL grants no trademark rights. Remove and replace those brand assets when you redistribute a modified version; see [TRADEMARK.md](TRADEMARK.md).

**Name**: the full name is `Void Of Voltage`; the repository, tags, asset filenames and everyday prose use `VOV`. Write `Void Of Voltage (VOV)` on first mention, then VOV only — the full name stays in legal files, the installer product name and window titles.

Third-party dependencies keep their own licenses. Brands with a public simplified mark use Simple Icons graphic data (CC0); the rest use monograms drawn for VOV. Both remain the trademarks of their owners and are used only to say which brand a device belongs to.

---

Made by [Ysto1oarX](https://github.com/Ysto1oarX) · [GPL-3.0-only](LICENSE)
