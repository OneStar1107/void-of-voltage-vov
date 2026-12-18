<div align="center">

# Void Of Voltage

**Every peripheral's battery, right in your taskbar. Read-only. No admin. No services. No telemetry.**

[Demo](#demo) · [Capabilities](#capabilities) · [Highlights](#highlights) · [Details](#details) · [Quick start](#quick-start) · [Build from source](#build-from-source) · [Docs](#documentation) · [Privacy & security](#privacy--security) · [License](#license) · [中文](README.md)

![release](https://img.shields.io/github/v/release/Ysto1oarX/VOV?label=release&color=FF002C)
![platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-2563EB)
![stack](https://img.shields.io/badge/Tauri%202-Rust-4F46E5)
![license](https://img.shields.io/badge/license-GPL--3.0--only-007EC6)
![readonly](https://img.shields.io/badge/read--only-no%20device%20writes-37D67A)
![telemetry](https://img.shields.io/badge/telemetry-zero-37D67A)

<img src="assets/readme/hero.png" width="100%" alt="VOV's three skins: VOID, AURORA and PORCELAIN My devices pages">

</div>

---

## What is this

Void Of Voltage（VOV）puts the battery level of your mice, keyboards, headsets and controllers where you already look: the taskbar, the notification area, a desktop widget, and a panel that opens with one click.

It sends read-only queries only. It never writes lighting, DPI, polling rate or macros. No services, no drivers, no admin rights, no telemetry. Network access happens only for the launch update check (which can be turned off) and the manual "Check for updates" button.

| Surface | What you see |
| --- | --- |
| **Taskbar band** | Up to 4 real battery readings in four forms, all supporting wired power ∞; left by default, right optional, and able to follow the selected display; display only, never steals focus |
| **Notification area** | Exactly one VOV entry in Windows' "Other system tray icons"; per-device tray icons can be switched on in Settings with tooltips such as "name · 82% · status" or "name · wired power" |
| **Panel** | Search, pin, drag to reorder; rename, hide, remove and per-surface switches live in Settings 01 |
| **Desktop widget** | Six forms, three sizes, card window / taskbar / right-side display modes, always-on-top switch, built-in characters and a custom image option |
| **Settings & display** | Eight pages; display selection reads the real monitors and draws a numbered arrangement map; minimizing Settings keeps the VOV taskbar button, closing hides it to the tray |

Four rules run through every surface: **no reading shows —, never 0%**; **wired power is a power state, never a fake percentage**; **queries only, no device writes**; **zero frames at rest, no focus stealing, no Alt+Tab**.

## Demo

<img src="assets/readme/demo.gif" width="100%" alt="Three skins: My devices, Appearance, Widgets, plus wired power schematics">

## Capabilities

| Capability | What it does |
| --- | --- |
| **Four taskbar forms** | Icon + figure, capsule, ring, dial; each skin has its own geometry and typography, dropping devices as width runs out instead of clipping |
| **Wired power** | A USB-powered-only keyboard, mouse or controller with no battery channel gets ∞, a plug badge and a full cold-teal gauge across all four taskbar forms, three panels, Settings, six widget forms, tray icons and hover labels; dark and light taskbars each get their own ink, and Stats shows no fake curve |
| **Real display picker** | Reads connected monitors, relative positions, resolution, scaling, primary flag and numbers; each skin draws a clickable arrangement map; the taskbar band and widget follow the selection |
| **Avoidance & fullscreen yield** | Positions against the real taskbar button group; fullscreen, auto-hide and third-party docks each have defined behaviour |
| **Three tray icon styles** | Brand mark as a level gauge, three level colours and a charging bolt; off by default, enabled per device in Settings 01 |
| **Three panels** | Single-column instrument / two-column cards / paper receipt; shared search, pinning, drag and keyboard reordering |
| **Six widget forms** | Multi-device, ring gauge, squircle, horizontal capsule, classic battery and light digits; S / M / L sizes, card window / taskbar / right-side display modes |
| **Real read-only readers** | ROG / ASUS, Logitech, Razer, SteelSeries, Corsair, Rapoo, ATK, VGN, MCHOSE, Flydigi, XIBERIA, HyperX, Sony, 8BitDo, HECATE, Dareu and more, plus Windows Bluetooth battery, standard HID Battery Strength and generic wired HID |
| **States and power are separate** | Normal / low / charging / full / asleep / connecting / wired power / unavailable / not connected; power verdicts are their own axis |
| **Eight Settings pages** | My devices / Appearance / Widgets / Alerts / Reading / General / Stats / About; changes save immediately, there is no Save button |
| **Bilingual & accessible** | One i18n source; Esc closes, focus wraps, reduced-motion follows both system and app, aria / title hydration; taskbar band, tray icons and hover label follow Windows light / dark |

<img src="assets/readme/wired-en.png" width="100%" alt="Wired power: three skins × four taskbar forms × dark and light taskbars">

## Highlights

<img src="assets/readme/panels.png" width="100%" alt="VOID, AURORA and PORCELAIN panels">

- **VOID · dark workbench**: 01–08 index rail and live preview; single-column panel, monospaced figures, red rules and red selection.
- **AURORA · light glass**: light cards, blue accents and capsule buttons; two-column card panel, blue only on selection and charging marks.
- **PORCELAIN · paper receipt**: warm paper, serif figures, ink rules and a red seal; the panel is a pinnable receipt.

All three skins share one device truth and one set of surface rules. **Settings** changes skins by swapping the document in the same window, same size, keeping the current section; panel, widget, tray menu and taskbar band each repaint in the active skin.

### Display selection

<img src="assets/readme/display-picker.png" width="100%" alt="The real display arrangement picker in three skins">

VOV reads the connected displays and draws them at their real relative positions and logical sizes, numbered from 1. The selected display gets a highlighted outline; the footer names it, its resolution and primary status. With more than one monitor, an "All displays" choice is also available.

## Details

<details>
<summary><b>Wired power: global linkage</b></summary>

<img src="assets/readme/wired-panels.png" width="100%" alt="Wired power: VOID, AURORA and PORCELAIN panels">

<img src="assets/readme/wired-widgets.png" width="100%" alt="Wired power: three skins × six widget forms">

 ∞ means USB-powered, not a battery percentage: icon + figure, capsule, ring and dial all show ∞ (no %), a plug badge, and a full cold-teal rail / arc / ticks / needle; the three panels, Settings, six widget forms, tray device icons and hover labels use the same language. A wired-only device has no battery to measure, so Stats says there is no level history and shows no waiting progress. **No invented numbers**: without a trusted reading the chip shows —, never 0%.

</details>

<details>
<summary><b>Taskbar band: three skins × four forms</b></summary>

<img src="assets/readme/band-forms.png" width="100%" alt="Three skins × four taskbar forms: icon + figure, capsule, ring, dial">

The band is drawn natively by `vov-band` with GDI+ inside a layered window owned by the taskbar — no resident WebView2. Box height is 32 DIP, up to 4 devices. It docks left by default and can switch to the right; below 88 DIP of usable width the whole band hides.

Chips display only: they do not take clicks or open the panel. Hovering shows a native small tooltip. The real band follows Windows light / dark; previews in Settings stay dark.

</details>

<details>
<summary><b>Icon + figure: type watermark, states and wired power</b></summary>

<img src="assets/readme/chips-en.png" width="100%" alt="Taskbar chips in three skins: type outline watermark, reading, asleep, charging, full and wired power">

The brand mark sits on the left, the figure in the middle, and a 17% type outline watermark (mouse, keyboard, headset, gamepad) sits at the right end. The watermark exists only in icon + figure form and never changes the slot width.

- **States**: asleep keeps the last real reading and dims; charging gets a bolt; full gets a check; unavailable uses neutral ink and a question mark; connecting shows three dots.
- **Wired power**: every form supports it — the figure slot shows **∞ (no %)**, a plug badge sits at the top-right of the mark or instrument, and the rail, arc, ticks and needle fill in cold teal. Dark and light taskbars have separate cold-teal ink values.
- **No invented numbers**: without a trusted reading the chip shows —, never 0%. Wired-only devices stay out of battery history and low-battery alerts.

</details>

<details>
<summary><b>Notification-area tray</b></summary>

<img src="assets/readme/tray-icons.png" width="72%" alt="24px tray device icons in three skins">

<img src="assets/readme/brand-marks.png" width="100%" alt="Brand marks on dark and light taskbars with their level states">

- The app icon is 24px. Left click toggles the panel; right click opens the skinned menu: Refresh now / Start with Windows / Taskbar position (side and alignment) / Settings / Quit VOV.
- **Windows' "Other system tray icons" keeps only one VOV entry.** Per-device icons appear in the taskbar tray and can be turned on or off per device in Settings 01.
- Device icons use the brand mark as a level gauge and colour it in three tiers: ≤20% red, 21–50% amber, 51–100% green; a charging bolt sits at the top right. Tooltips read "name · level · state", or "name · wired power".
- Three frames: VOID unboxed, AURORA a thin ring, PORCELAIN a double border.

</details>

<details>
<summary><b>Brand marks</b></summary>

<img src="assets/readme/brand-marks-list.png" width="100%" alt="VOV brand marks: 77 brands in dark and light taskbar ink">

77 brands, each one 24×24 path, with separate ink for dark and light taskbars. Marks come from Simple Icons (CC0) simplified shapes, monochrome redraws from official references and VOV's own geometric wordmarks. They are trademarks of their owners, used only to identify a device's brand; see [TRADEMARK.md](TRADEMARK.md).

</details>

<details>
<summary><b>Panel</b></summary>

- All three panels support Ctrl+K search, click to pin/unpin, drag to reorder and Alt+↑/↓ keyboard reordering. Pinning has no cap; the newest pin is first; click again to unpin and return to the table order.
- The panel lists every visible device; it is not filtered by surface switches and never shows hidden devices. Rename, hide / restore, remove and per-device tray / taskbar / widget switches live in Settings 01.
- Click outside, press Esc or use the panel's own close button. PORCELAIN's ⋯ menu offers "Refresh snapshot / Close panel".
- Wired devices show ∞ with a plug mark; when every visible device is wired, the panel header summary also reads ∞.

</details>

<details>
<summary><b>Desktop widget</b></summary>

<img src="assets/readme/widget-forms.png" width="100%" alt="The six widget forms in VOID Settings 03">

<img src="assets/readme/widget-void.png" width="40%" align="right" alt="VOID multi-device desktop widget">

Six forms: multi-device, ring gauge, squircle, horizontal capsule, classic battery and light digits; S / M / L sizes, up to four devices; cards have no outer shadow.

- Three display modes: card window (drag with 8px grid snap, clamped to the work area, position persists across restarts) / taskbar / right screen edge.
- Four built-in characters (slime / ghost / battery cat / robot) plus your own PNG / GIF / WebP / JPEG (≤4 MiB).
- Switches: lock position, always on top, click-through (the top-right handle still drags), charge motion. Transparent, borderless, never steals focus, no Alt+Tab; zero frames at rest.
- Wired-only devices appear in all six widget forms as ∞ with a plug mark, a full cold-teal fill and the state word "Wired power".

</details>

<details>
<summary><b>Settings, wizard and notifications</b></summary>

| Page | Contents |
| --- | --- |
| **01 My devices** | Online / asleep / not shown in taskbar groups; rename, pin, hide / restore, remove, drag or Alt+↑/↓ order; per-device tray, taskbar and widget switches; "Adapt new device" and "AI adapt assistant" |
| **02 Appearance** | Taskbar form, surface, per-device type badge, live preview, three skin cards, ring style, paired host, display picker |
| **03 Widgets** | Desktop switch, six form thumbnails, S/M/L, all / featured only, display mode (card window / taskbar / right side), character and custom image, lock, always on top, reset position, click-through, charge motion |
| **04 Alerts** | Low-battery alert and threshold 15 / 20 / 30, full alert, charging alert, quiet hours, defer during fullscreen games or presentations |
| **05 Reading** | Refresh interval 1 / 5 / 15 / 30 min, faster while charging, slower when asleep, read now, reader list and errors |
| **06 General** | 中文 / English, start with Windows, start minimized to tray, single instance, check for updates at launch, Ctrl+K quick search, reduced motion, reset defaults |
| **07 Stats** | 7 / 14 days per device; battery curve, threshold line, active drain, standby drain, recorded days; wired-only devices say there is no battery to measure and no level curve |
| **08 About** | Version, size, memory, idle CPU, check-for-updates and download status |
| **Adapt wizard** | Pick device → pick method (estimate / capture / AI) → verify; estimates are marked as estimates and replaced by real readings |
| **AI adapt assistant** | Pick device → generate read-only diagnostics and a prompt → hand to any agent → paste the returned JSON rule → validate and test → save; three skinned windows |
| **Notifications** | Low and full alerts are deduplicated per 6 hours; charging alert once per session; three independent switches; muted in quiet hours, fullscreen alerts queued and merged afterwards |
| **Windows** | Settings is always 1120×780 with three layouts; changing skin swaps the document and keeps the section; minimize keeps the VOV taskbar button, closing hides to tray |

</details>

<details>
<summary><b>Readers & states</b></summary>

<img src="assets/readme/status-en.png" width="100%" alt="VOV device states: normal, low battery, charging, full, asleep, connecting, wired power, unavailable, not connected">

VOV reads only battery fields that devices publish or their vendors' read-only protocols:

| Source | Devices |
| --- | --- |
| **Windows Bluetooth battery / standard HID Battery Strength** | Bluetooth peripherals and HID devices that expose Battery Strength |
| **ASUS ROG / Omni, ASUS Bluetooth GATT** | ROG Azoth, Gladius, Harpe, Claymore keyboards, mice and headsets |
| **Logitech HID++ 2.0 / LIGHTSPEED** | Logitech mice and headsets |
| **Razer, SteelSeries, Corsair, HyperX, Rapoo, Dareu, AULA, EVision, Sinowealth and more** | Matching keyboards, mice and headsets |
| **ATK / VGN / MCHOSE / XIBERIA / Flydigi / 8BitDo / Sony / HECATE and more** | Matching mice, keyboards, headsets and controllers |
| **Generic USB HID wired peripherals / XInput wired pads** | Wired-only keyboards, mice and controllers with no battery channel show "Wired power" ∞ |
| **Read-only rules imported through Adapt Assistant** | User or community-supplied HID query rules |

- Normal refresh is 1 / 5 / 15 / 30 minutes (default 5); charging devices may speed up to 1 minute; asleep or unreadable devices back off up to 1 hour; periodic reads pause during fullscreen games or presentations.
- A device's own "not charging" exits charging immediately; devices without a charge bit use rising-evidence inference (two samples and a 60-second gate); a falling level never creates "Charging".
- Vendor battery and Windows cache are trusted only when within 1 percentage point; on conflict the last real reading stays. Connecting is a transition ended only by a fresh real reading.

Protocol and sampling details live in [ARCHITECTURE.md](ARCHITECTURE.md) and [VERIFICATION.md](VERIFICATION.md).

</details>

<details>
<summary><b>Startup & footprint</b></summary>

<img src="assets/readme/startup.png" width="100%" alt="0.11.8 startup timeline: process 24ms, tray 69ms, band window 85ms, band first frame 112ms, settings page 630ms, first full scan 1033ms">

Tray and taskbar band come first: process at 24ms, tray at 69ms; the native band window is created at about 85ms and draws its first frame at 112ms; the settings page is ready at about 630ms and the first full scan finishes at 1033ms (6 devices, 150%, `--boot-trace`). Working set is trimmed at 7s. After an Explorer restart, DPI change or side switch the band rebuilds and prefers the cached last frame.

<img src="assets/readme/about.png" width="80%" alt="VOV Settings 08 About">

</details>

## Quick start

| Download | Notes |
| --- | --- |
| [Latest release](https://github.com/Ysto1oarX/VOV/releases/latest) | Provides `VOV-<version>-win64.zip` (portable) and `VOV<version>.exe` (NSIS installer); unzip the portable package and run `vov.exe` |

Windows 10 / 11 x64 with **WebView2** (bundled on Windows 11 and usually installed with Edge on Windows 10).

1. Unzip the portable package, or run the installer and open `vov.exe`.
2. First launch scans connected peripherals; the taskbar band and tray appear automatically.
3. Left click the tray toggles the panel; right click opens the menu; Settings is in the menu or behind the panel gear.
4. Page 01 controls tray / taskbar / widget per device; page 02 picks the taskbar form, skin and display; page 03 picks widget form, size and placement.

- Only one instance runs; launching again exits immediately.
- Start with Windows is on by default and can be disabled in the tray menu or Settings 06; the installer's uninstall entry is in Settings → Apps → Void Of Voltage.
- Delete `%APPDATA%\VOV` and `%LOCALAPPDATA%\VOV` to clear preferences, notification memory, logs and update staging.
- Builds are unsigned; SmartScreen may show "Unknown publisher" on another PC — choose "Run anyway".

## Build from source

~~~powershell
# Working directory: app/src-tauri
cargo build --release
# Output: target/release/vov.exe

# Repository root: build the NSIS installer (written to dist/)
powershell -File tools/build-installer.ps1
~~~

- Requires the Rust MSVC toolchain, Visual Studio 2022 C++ build tools, Windows 10/11 SDK, Node.js (generators and gates) and WebView2 Runtime.
- `cargo test --workspace` covers the shell and `vov-core`, `vov-hid`, `vov-hidprobe`, `vov-band`; `node tools/linkage-check.mjs` checks three-skin, menu, preference and i18n wiring; `node tools/verify-band-matrix.mjs` checks band geometry.
- `app/data/*.json` is generated from `design/prototypes/core.js` by `node tools/extract-data.mjs`; do not edit it by hand.
- Brand and type marks: `node tools/build-band-marks.mjs`, `node tools/build-tray-marks.mjs`, `node tools/build-type-web.mjs`.
- Developer hooks: `--settings=<page>`, `--panel=<skin>`, `--widget=<form>`, `--skin-test=<skin>`, `--boot-trace`, `--dump-icons=<dir>` and others.

## Documentation

| Document | Contents |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Layout, module boundaries, window gate, data flow, state machine, startup and performance |
| [VERIFICATION.md](VERIFICATION.md) | Automated checks, real-machine evidence and acceptance methods |
| [CHANGELOG.md](CHANGELOG.md) | User-visible changes in every release |
| [SECURITY.md](SECURITY.md) | Vulnerability reporting, read-only boundary, network scope and update verification |
| [LICENSE](LICENSE) / [TRADEMARK.md](TRADEMARK.md) | GPL-3.0 code license and brand asset boundary |
| [README.md](README.md) | Chinese documentation |

## Privacy & security

- **Read-only**: sends query reports only; never writes lighting, DPI, polling rate, macros or firmware.
- **No admin, services or drivers**: HID queries run in the current user session; the taskbar band is a native window owned by the taskbar.
- **Zero telemetry**: no analytics, crash reporting or behavioral uploads. Raw Input only detects device activity.
- **Network scope**: the launch check can be disabled; about six seconds after launch VOV reads the latest GitHub release; only pressing "Check for updates" downloads and installs. Update assets are not code-signed and carry no independent hash verification.
- **Local data**: `%APPDATA%\VOV` stores state, notification dedupe memory and custom character images; `%LOCALAPPDATA%\VOV` stores logs, taskbar position and update staging; WebView2 cache lives at `%LOCALAPPDATA%\com.vov.desktop\EBWebView`.

Report security issues to hyx110702@163.com; do not post credentials or private source in a public issue. See [SECURITY.md](SECURITY.md).

## License

The code is released under [GNU General Public License v3.0](LICENSE), SPDX `GPL-3.0-only`; redistributing modified versions requires keeping the license and copyright notices and publishing corresponding source under the same license.

Names, logos, wordmarks, the app icon and screenshots are **not licensed with the code**; GPL does not grant trademark rights. Replace those brand assets when redistributing a modified build; see [TRADEMARK.md](TRADEMARK.md).

**Name**: the full name is `Void Of Voltage`; the repository, tags, asset filenames and everyday copy use `VOV`. Use the full name on first mention, then VOV.

Third-party dependencies keep their own licenses. Brand marks come from three sources: Simple Icons (CC0) simplified shapes, monochrome redraws from official references and VOV's own wordmarks. They are trademarks of their owners and identify a device's brand only.

---

Made by [Ysto1oarX](https://github.com/Ysto1oarX) · [GPL-3.0-only](LICENSE)
