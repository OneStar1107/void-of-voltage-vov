<div align="center">

# Void Of Voltage

**Every peripheral's battery, right on the taskbar. Read-only, no admin, no service, zero telemetry.**

[Demo](#demo) · [Quick start](#quick-start) · [Capabilities](#capabilities) · [Three skins](#three-skins) · [Brand marks](#brand-marks) · [Recognition](#recognition-and-reading) · [Settings](#settings-wizard-notifications-hover) · [Verification](#verification) · [Docs](#documentation-map) · [中文](README.md)

![release](https://img.shields.io/github/v/release/OneStar1107/VOV?label=release&color=FF002C)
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

It only sends query reports. It never writes lighting, DPI, polling rate or macros. It installs no service and no driver, asks for no administrator rights, ships zero telemetry, and stays offline except for the update check you allow. One process, four surfaces:

| Surface | What you see | How the three skins differ |
| --- | --- | --- |
| **Taskbar strip** | Up to 4 devices, four forms, left or right side | Slot width, typography, brand marks, rules, rings and dials are redrawn per skin |
| **Tray** | App icon plus opt-in per-device icons; name · level · state tooltip | Three device-icon frames: plain / thin ring / double square |
| **Panel** | Search, pin, rename, hide, per-device surface switches | Single-column instrument list / two-column glass grid / paper receipt |
| **Desktop widget** | Six forms, three sizes, four placements, pets and a charge animation | Each form has its own material and type in each skin |

Settings collects all of it into 8 pages. The wizard covers devices without a public protocol. The tray menu keeps five items.

Four rules hold across every surface: **an absent reading is —, never 0%**; **queries only, no device writes**; **zero frames at rest, no resident polling**; **never steals focus, never enters Alt+Tab**.

## Demo

<img src="assets/readme/demo.gif" width="100%" alt="Three skins: devices, appearance (taskbar forms), widgets">

<sub>Three skins × Devices / Appearance / Widgets, all from real windows. No composited UI.</sub>

## Capabilities

| Capability | What was actually built | Evidence you can check |
| --- | --- | --- |
| **Four taskbar forms** | Icon + number, capsule, ring, dial; each skin has its own dimensions and drawing; fits fewer devices instead of clipping | Real captures of 3 skins × 4 forms |
| **Avoidance and fullscreen** | Centered and left-aligned both read the real app-button group and hide the whole strip when the sample is unknown; fullscreen, third-party docks and auto-hide each get an explicit landing spot | Captures of apps opening, fullscreen switches and a dock covering the bar |
| **Three tray icon skins** | Brand mark as a progress fill, three level bands, charge bolt, blank base without a reading; white ink on dark, black ink on light | `--dump-icons` exports real 24px bitmaps from a running VOV |
| **Three panel structures** | VOID instrument list / AURORA card grid / PORCELAIN receipt; same search, pin, rename, hide and surface switches | The three panels differ in width, height and grouping (see [Three skins](#three-skins)) |
| **Six widget forms** | Multi, ring, squircle, capsule, battery, digits; S/M/L and four placements | All six are real widget-page iframes, not mockups |
| **Real read-only reads** | ASUS Omni, XIBERIA T7 / T7 GT, Logitech HID++ 2.0, Windows Bluetooth battery; queries only | Five devices on this machine: Falchion X, Gladius III AP, T7 GT, Xbox controller, FlyDigi BS2 Pro |
| **Six states + two transitions** | Normal / low / charging / full / asleep / unknown; plus connecting / disconnected | `status.png` covers eight words; a missing read is — |
| **Eight settings pages** | Devices / Appearance / Widgets / Alerts / Reading / General / Stats / About; writes immediately, no Save button | All three skins share one window; a skin swap only swaps the document, it never rebuilds the window |
| **Follows Windows light/dark** | Taskbar strip and tray icons re-ink live; panels and settings keep their skin | The same icon captured on dark and light taskbars |
| **Bilingual and accessible** | One i18n set for three skins; Esc closes, focus wraps, reduced motion has two channels, aria/title are hydrated | EN/ZH keys align one to one; focus wraps front-to-back |
| **Idle cost** | The native band keeps no WebView2 surface; zero frames at rest | Details in [PERFORMANCE.md](PERFORMANCE.md) |

## Three skins

<img src="assets/readme/panels.png" width="100%" alt="VOID, AURORA and PORCELAIN panels">

<sub>The same devices, the same moment, the same 150% scaling. Width, grouping, numerals and rules all differ.</sub>

### VOID · dark workbench

- A 01–08 index rail on the left, live preview on the right; monospaced numerals, small caps, a 2px red tick.
- The panel is a single-column instrument list: wireframe device icon, large numeral, pin/hide only on hover.
- The taskbar chip carries a 17% type-outline watermark; capsule, ring and dial each have their own height and drawing.
- Built for long stares at data: low-contrast ground, only numbers and state take ink.

### AURORA · light glass

- A two-column card grid with hairline edges, soft shadows and no hard dividers; blue appears only in rings, stars and charge.
- The panel is a two-column device grid: icon, large numeral, name, with search and a tool row underneath; a third device drops to the second row.
- The taskbar uses a capacitive capsule, a three-segment arc ring and a ticked dial; the settings page right side is a real taskbar preview.
- Built for light desktops: grouping by space, not by lines.

### PORCELAIN · paper receipt

- Paper white, serif numerals, a double frame, dotted rules, a torn edge and a date; it reads like a freshly printed battery receipt.
- The panel is a paper receipt: device rows, total/average, tool row; state words sit in a fixed right column.
- The taskbar chip is a brand mark, a serif numeral and an ink rule directly underneath; PLATE 01 is its specimen.
- Built for people who like print: no glow, no gradient, only ink and margin.

> All three share the same `RP` device truth and surface rules. A skin swap only swaps the document: no window rebuild, no jump, no white flash, and the current section is kept.

## Icon + figure: type watermark and sleep

<img src="assets/readme/chips-en.png" width="100%" alt="Taskbar icon + figure chips in three skins: 17% type-outline watermark, sleep ring, charging bolt and full check">

<sub>1:1 crops of real 150% captures; zooms are NEAREST 3x. Left to right: a sleeping mouse at 85%, a sleeping keyboard at 77%, a full headset at 100%.</sub>

A chip is not "an icon plus a percentage". The brand mark sits on the left, the figure in the middle, and a 21px outline of the device type sits behind the figure at the right end — mouse, keyboard, headset and gamepad each have their own contour at 17% ink. A same-size logo and outline cross each other into a smudge, so the type cue steps behind the number: recognize the type first, read the number second, and neither fights the other.

Sleep is a first-class state, not "no reading": the trim (brand mark, arc, rule, bolt, check) drops to 38%, the figure keeps its last real reading, and a 4px hollow ring appears in the top-left corner. Full is a check, charging is a bolt, and only a missing reading shows an em dash.

Three skins typeset the same facts in three ways:

- **VOID**: 26px tall, monospaced figures, a 2.5px rule under the digits; 21px watermark.
- **AURORA**: 26px tall, thin figures, a 1px continuous arc under the digits; 20px watermark; when asleep the arc and dot fade to 38% while the figure stays mid-grey.
- **PORCELAIN**: 26px tall, serif figures, a 1px ink rule directly under the digits; 21px watermark, printed in pale ink.

The watermark, the hollow ring, the bolt and the check are positioned layers: they never change the slot width, so a chip does not reflow when a device falls asleep or starts charging.

## Tray

<img src="assets/readme/tray-icons.png" width="72%" alt="Three skins' real 24px tray device icons: plain, thin ring, double square">

<sub>Real 24px icons exported from a running VOV with `--dump-icons`, dark taskbar. Keyboard, mouse and headset.</sub>

<img src="assets/readme/brand-marks.png" width="100%" alt="75 brand marks in dark and light taskbar ink, four ink states">

<sub>The same mark on dark and light taskbars with the four ink states (no reading / ≤20% / 21–50% / 51–100%). White ink does not disappear on a light bar; the pixels are the tray 24px bitmaps at NEAREST 2x.</sub>

- The app icon is a 24px ghost + bolt. Device icons use the brand mark as the progress bar.
- Three level bands: ≤20% red, 21–50% amber, 51–100% green. Charging shrinks the mark to 18px and floats a bolt top-right.
- No reading: only the base is painted and the tooltip says —. Unknown brands use a rounded square + dash.
- Three skins, three frames: VOID plain, AURORA thin ring, PORCELAIN double square.
- Device icons start in the Windows overflow area and can be enabled per device on settings 01; the tooltip is always name · level · state.
- The right-click menu has five items: Refresh now / Start with Windows / Taskbar position / Settings / Quit. It follows the saved skin.

## Brand marks

<img src="assets/readme/brand-marks-list.png" width="100%" alt="VOV brand marks: 75 brands in dark and light taskbar ink">

<sub>75 brands, one ink set per taskbar theme; every mark comes from the same 24×24 path data the product draws.</sub>

- Nine brands use their official simplified mark (Simple Icons, CC0 graphic data): the ROG eye, Logitech G, Razer, SteelSeries target, Xbox, PlayStation, Microsoft square, Sennheiser and Poly.
- The other 66 are traced pixel-for-pixel from official artwork into a single 24×24 monochrome path each: Nintendo's Joy-Con pair, Corsair's sails, the Kingston head, Machenike's shield, Wooting's frame, HHKB, Realforce, IQUNIX, MCHOSE, ATK, VGN, Finalmouse, Pulsar, QPAD, Keychron, KZZI, NewMen, Jelly Key, Moondrop, Raijintek… every one checked against its artwork, none hand-drawn approximations.
- Every mark is **one 24×24 path**: no background, no gradient, no embedded bitmap. `assets/brand-svg/` ships three exports — `<id>.svg` with `fill="currentColor"`, `light/<id>.svg` in dark ink #1A1D25 for light taskbars, and `dark/<id>.svg` in light ink #F2F4F7 for dark taskbars.
- Taskbar chips, panel, settings, widgets and tray icons share one path table: `app/ui/brand-marks.js` is the single source, `tools/build-band-marks.mjs` bakes the native band's Rust table and `tools/build-tray-marks.mjs` packs the tray bitmaps.

The brand of a device is decided by product name first and vendor id second: when one vendor makes both controllers and office mice (Microsoft), an Xbox pad wears the sphere and an office mouse wears the four squares.

## Panel

Three panels differ in size, grouping, numerals and tool row: one-column instruments, a two-column card grid, a paper receipt, over one device truth.

All three support:

- Search (Ctrl+K); unlimited pinning, newest pin first, click again to unpin and return to the table position; pin order persists.
- Rename (up to 32 characters), hide / show, forget; hidden devices stay in the "not on the taskbar" group.
- Per-device switches for tray / taskbar / widget; online, asleep and hidden groups.
- Close by clicking outside, Esc, or the panel's own ×. Focus trapping and Esc work in settings too.
- Pinning only affects the panel list; the taskbar and widget still follow the device-table order, so two surfaces never disagree.

## Desktop widget

<img src="assets/readme/widget-forms.png" width="100%" alt="VOID's six real widget forms">

<sub>Six forms from the same real iframe page, not mockups.</sub>

<img src="assets/readme/widget-void.png" width="46%" align="right" alt="VOID multi-device widget on the desktop">

| Form | Best for |
| --- | --- |
| Multi | One or more devices: name + level + state + remaining time |
| Ring | One device: ring + numeral |
| Squircle | One device: rounded square + numeral |
| Capsule | One row: brand mark + level + state |
| Battery | Four fixed columns: name + battery + level + state |
| Digits | A large numeral, one device |

- Three sizes S / M / L (0.8 / 1 / 1.25), all six forms; up to 4 devices.
- Four placements: card window / centered above the taskbar / right screen edge / top-right floating number. Fixed placements cannot be dragged.
- Free dragging snaps to an 8px grid, clamps to the work area and eases back when it overshoots; the position survives a restart.
- Lock, click-through and charge animation switches; four built-in pixel pets whose mood follows the primary device; import your own PNG / GIF / WebP / JPEG (≤4 MB).
- Transparent, borderless, never steals focus, no Alt+Tab entry; zero frames at rest, no infinite blink.
- "Featured only" reads the panel's pinned set; "All devices" takes the first 4 in device-table order.

## Settings, wizard, notifications, hover

| Surface | Detail |
| --- | --- |
| **Eight settings pages** | Devices / Appearance / Widgets / Alerts / Reading / General / Stats / About; each skin has its own structure; the window is 1120×780, and a skin swap only swaps the document |
| **Wizard** | Pick a device → pick a method (estimate / capture / AI) → verify; estimates are marked estimated and replaced by real reads |
| **Notifications** | Low / full / charging, each with its own switch; six-hour memory survives a restart; no emoji, only the fact and the next step |
| **Hover label** | Name · level · state in each skin's ink; a native window driven by the low-level hook, not DOM hover |
| **Tray menu** | Five items, follows the saved skin; AURORA/PORCELAIN card heights are tuned so the last item is never clipped |

> Whether a system notification appears depends on Windows notification settings, Do Not Disturb and full-screen state. VOV sends it; it does not claim it was shown.

## Recognition and reading

VOV only sends query reports. All four read paths live in Rust, and every protocol parser can be unit-tested without hardware:

| Path | Device / transport | Query and evidence | Verified here |
| --- | --- | --- | --- |
| **ASUS Omni** | ROG Falchion X / Gladius III AP, 2.4G; `0xFF00` keyboard, `0xFF01` mouse | 14-byte vendor report; paired PIDs `0x1C25` / `0x1A72`; must read with `FILE_FLAG_OVERLAPPED`, `HidD_GetInputReport` returns all zeroes on these channels | Both channels stable on this machine |
| **XIBERIA T7** | 36F9:F008, `0xFF00` | `55 65 00`, 300 ms timeout, byte[3] level | Real hardware |
| **XIBERIA T7 GT** | 36F9:F009, `0xFF90` | `55 10 01 00`, 900 ms timeout, byte[7] level; `55 10 01 08 00 64 36 00` (link down) means the dock or USB cable is powering it | Real hardware, 100%, matches the official HUB |
| **Logitech HID++ 2.0** | `0x1000` / `0x1001` / `0x1004` | Byte-level parser and unit tests | No Logitech hardware here; **not verified on hardware** |
| **Windows Bluetooth battery** | Standard Bluetooth battery property `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}` | Only HID / audio-profile devices, or devices whose name looks like a peripheral; phones are excluded | FlyDigi BS2 Pro / Xbox controller |

**Cadence**

- Normal 1 / 5 / 15 / 30 minutes; charging rows 1 minute; all asleep doubles the interval.
- The two ASUS channels are polled separately: 500 ms while you use the mouse or keyboard, 2 s idle.
- HID arrival / removal is read at once, then followed up at 0 / 250 / 700 / 1500 / 3500 / 7000 ms.
- A 2.4G channel with four silent passes (about 2 s at the fast cadence) is called asleep; the slow cadence uses three passes + 45 s of silence.
- A sleeping chip keeps its last level and dims; a wake shows the last read first, then the new read replaces it.

<img src="assets/readme/status.png" width="100%" alt="VOV state vocabulary: normal, low, charging, full, asleep, connecting, unknown, disconnected">

<sub>State is the context of a reading, not decoration. Without a trustworthy read the number is —, never 0%.</sub>

**Charging detection**: a device that says "not charging" leaves charging/full on that same sample. Hardware without a charge pin is inferred from a rise of at least 1 percentage point within six hours, with at least two samples at least 60 s apart. Three minutes without new evidence voids the conclusion. A falling level never produces "charging".

## Startup and idle cost

The native band keeps no WebView2 surface: the taskbar strip is drawn with GDI+ and three skins × four forms are all painted natively. A skin swap, side switch, DPI change or Explorer restart paints the previous frame at once, then updates. Creating or re-attaching the band also unbinds its IME context, so an input method never injects into a window that only shows battery levels.

The measured startup timeline, memory and idle CPU live in [PERFORMANCE.md](PERFORMANCE.md).

## Quick start

| Download | Best for |
| --- | --- |
| [VOV portable build](https://github.com/OneStar1107/VOV/releases/latest) (`VOV-0.9.4.1.0.9.3-win64.zip`) | Unzip anywhere, run `vov.exe`; no admin rights, no services, no device writes |

Windows 10 / 11 x64 with the system **WebView2** runtime (bundled with Windows 11; usually present on Windows 10 through Edge).

1. Unzip the portable build and run `vov.exe`.
2. Double-click `vov.exe`; the first launch scans attached peripherals and the taskbar/tray appear.
3. Right-click the tray → Settings, or left-click the tray to open the panel.
4. On settings 01 choose tray / taskbar / widget per device; on 02 choose the taskbar form, position and skin.
5. Start with Windows is on the tray menu or settings 06.

- One instance only: a second launch exits immediately, so there are never two taskbar bands.
- Uninstall from Settings → Apps. The program folder and Start-menu entry are removed; `%APPDATA%\VOV` keeps preferences and names. Delete that folder for a clean slate.
- The build is not code-signed, so SmartScreen may show "Unknown publisher" on another PC; "Run anyway" is expected.
- The updater only accepts the GitHub HTTPS release and the `VOV-<version>-win64.zip` layout; download, replace and restart all happen inside VOV.

## Build from source

~~~powershell
# working directory: app/src-tauri
cmd /c "E:\sdk-nuget\build-vov.bat build --release"
# output: target/release/vov.exe + deskband11lib.dll next to it
npx @tauri-apps/cli build --bundles nsis
~~~

- Requires the Rust MSVC toolchain, Visual Studio 2022 C++ build tools and the Windows 10/11 SDK.
- `cargo test --workspace` covers the shell and `vov-core`; `vov-core` has no Tauri dependency and can be tested alone.
- The data contract is `app/data/*.json`, generated from `design/prototypes/core.js` by `tools/extract-data.mjs`; do not edit it by hand.
- Local acceptance hooks: `--boot-trace`, `--settings=<page>`, `--panel=<skin>`, `--widget=<form>`, `--band-align=left|center|right`, `--dump-icons=<dir>`, `--report`.

## Verification

~~~powershell
cargo test --workspace
node tools/linkage-check.mjs
~~~

Two things must pass every release: unit tests over the shell and `vov-core`, and `linkage-check` over the three skins, three menus, preferences and i18n. Commands, screenshots and unverified items are in [VERIFICATION.md](VERIFICATION.md).

- Taskbar: real captures of 3 skins × 4 forms × dark/light; each left alignment, right alignment, auto-hide, a third-party dock and a fullscreen switch has its own capture.
- Hover: a real cursor on a chip shows the label directly above it; moving away hides it.
- Surfaces: three skins × Devices / Appearance / Widgets / Panels.
- Icons: `--dump-icons` exports real 24px bitmaps from a running VOV; the brand set is in [Brand marks](#brand-marks).

**Not verified**: dual monitors, non-150% DPI, real screen-reader speech, real-human rapid clicking, Windows 10 hardware, Logitech HID++ hardware; no real third-party dock is installed (verified with a same-shape synthetic bar). Known differences are listed in [VERIFICATION.md](VERIFICATION.md).

## Documentation map

| Document | Content |
| --- | --- |
| [CHANGELOG.md](CHANGELOG.md) | User-visible changes only, per release |
| [PERFORMANCE.md](PERFORMANCE.md) | Startup timeline, what changed, the WebView2 floor, next steps |
| [VERIFICATION.md](VERIFICATION.md) | Commands, evidence, unverified items |
| [SECURITY.md](SECURITY.md) | Vulnerability reports, read-only boundary, update checks |
| [RELEASING.md](RELEASING.md) | Version, build, package, tag, release |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Current layout, module boundaries, window gate, data flow |
| [LICENSE](LICENSE) / [TRADEMARK.md](TRADEMARK.md) | GPL-3.0 code license and brand-asset boundary |

## Privacy and security

- **Read-only**: query reports only; no lighting, DPI, polling-rate, macro or firmware writes.
- **No admin, no service, no driver**: HID queries run in the current user session; the taskbar band is a Deskband child of Explorer.
- **Zero telemetry**: no analytics, no crash upload, no background network requests.
- **The only network call**: one GitHub Release API check at launch (can be turned off) and the manual "Check for updates" that downloads our own `win64.zip`.
- **Data stays local**: `%APPDATA%\VOV\state.json` keeps preferences, names, hidden/pinned state, logs and notification memory. Delete the folder to clear it.
- **What it never does**: screenshot, read chats, scan other folders, or write device settings.

Report a security issue to hyx110702@163.com; do not put credentials or private source in a public issue. See [SECURITY.md](SECURITY.md).

## License

Code is released under the [GNU General Public License v3.0](LICENSE), SPDX identifier `GPL-3.0-only`. You may run, study, modify and redistribute the code; if you distribute a modified version, keep the license and copyright notices and publish the corresponding source under the same license.

The name, logo, wordmark, app icon and screenshots are **not covered by the code license** and remain all rights reserved; the GPL grants no trademark rights. Remove and replace those brand assets when you redistribute a modified version; see [TRADEMARK.md](TRADEMARK.md).

**Name**: the full name is `Void Of Voltage`; the repository, tags, asset filenames and everyday prose all use the short name `VOV`. Write `Void Of Voltage (VOV)` on first mention, then VOV only — the full name stays in legal files, the installer product name and window titles.

Third-party dependencies keep their own licenses. Brands with a public simplified mark use Simple Icons graphic data (CC0); the rest use monograms drawn for VOV. Both remain the trademarks of their owners and are used only to say which brand a device belongs to.

---

Made by [OneStar1107](https://github.com/OneStar1107) · [GPL-3.0-only](LICENSE)
