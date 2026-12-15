<div align="center">

# Void Of Voltage

**See every peripheral's battery right on the Windows taskbar. Read-only, no administrator, no service, zero telemetry.**

[Demo](#demo) · [Core capabilities](#core-capabilities) · [Project highlights](#project-highlights) · [Project details](#project-details) · [Quick start](#quick-start) · [Build from source](#build-from-source) · [Documentation](#documentation) · [Privacy and security](#privacy-and-security) · [License](#license) · [中文](README.md)

![release](https://img.shields.io/github/v/release/Ysto1oarX/VOV?label=release&color=FF002C)
![platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-2563EB)
![stack](https://img.shields.io/badge/Tauri%202-Rust-4F46E5)
![license](https://img.shields.io/badge/license-GPL--3.0--only-007EC6)
![readonly](https://img.shields.io/badge/read--only-no%20device%20writes-37D67A)
![telemetry](https://img.shields.io/badge/telemetry-zero-37D67A)

<img src="assets/readme/hero.png" width="100%" alt="VOV three skins: VOID, AURORA and PORCELAIN device pages">

<sub>VOID / AURORA / PORCELAIN: one set of device facts, three structures, not three colour swaps. 150%, real windows.</sub>

</div>

---

## What this is

Void Of Voltage (VOV) puts the battery level of your mouse, keyboard, headset and controller where you already look: the taskbar, the notification area, a desktop widget, and a panel that is one click away.

It only sends query reports; it never writes lighting, DPI, polling rate or macros. No service, no driver, no administrator, no telemetry. Network access happens only for the optional launch update check and the manual "Check for updates" action.

| Surface | What you see | How the three skins differ |
| --- | --- | --- |
| **Taskbar band** | Up to 4 visible devices with live levels in four forms; docked left by default or moved to the right (always right-aligned there); display only, never steals focus | Slots, type, brand mark, rules, arcs and ticks are drawn natively per skin |
| **Notification area** | One app icon; optional per-device icons with a "name · level · state" tooltip | Three device-icon frames: none / thin ring / double square |
| **Panel** | Search, pin and drag-reorder; per-device switching lives in Settings | Single-column instrument / two-column cards / paper receipt |
| **Desktop widget** | Six forms, three sizes, four placements, four built-in characters and custom art | Every form has its own material and typography on each skin |

Four rules run through every surface: **a missing level is —, never 0%**; **queries only, no device writes**; **zero frames while idle**; **no focus theft, never in Alt+Tab**.

## Demo

<img src="assets/readme/demo.gif" width="100%" alt="Three skins: device page, appearance (taskbar forms), widget">

<sub>Three skins × Devices / Appearance / Widgets, all captured from real 0.9.6 windows; no synthetic interface.</sub>

## Core capabilities

| Capability | What it does |
| --- | --- |
| **Four taskbar forms** | Icon + figure, capsule, ring and dial; each skin has its own sizes and drawing, and drops devices by available width instead of clipping |
| **Avoidance and fullscreen yield** | Positions itself from the real taskbar button group; drops 4 → 3 → 2 → 1 when space runs out; handles fullscreen, auto-hide and third-party docks |
| **Three tray device-icon frames** | Brand mark as a level bar, three level colours, charging bolt; device icons are off by default and enabled per device in Settings 01 |
| **Three panel structures** | Instrument list / card grid / paper receipt; the same search, pin, drag and keyboard reorder on all three |
| **Six widget forms** | Multi-device, ring dial, squircle, wide capsule, classic battery, light digits; S / M / L sizes and four placements |
| **Real read-only readers** | ASUS Omni, ASUS Bluetooth vendor GATT, XIBERIA T7 / T7 GT, Logitech HID++ 2.0, the Windows Bluetooth battery property, standard HID Battery Strength, Compx 17-byte, EVision power_info, Airoha RACE, MCHOSE/XIBERIA headset 55 65 / 55 AA frames, Flydigi V1 0xEC telemetry, Sinowealth 65-byte feature reports, Dareu Jm 17-byte, TickType EVO, and read-only adapter rules imported through the AI adapter assistant |
| **State and power kept apart** | Normal / low / charging / full / asleep / connecting / unavailable, plus Not connected when the channel is unreachable; PowerState is six separate labels |
| **Unified sampling and consistency** | Each poll is a verdict, heartbeat, miss or skip; vendor level and Windows cache must agree within 1 percentage point, otherwise the last measured level is kept |
| **Eight Settings pages** | Devices / Appearance / Widgets / Alerts / Reading / General / History / About; every change saves immediately, there is no Save button |
| **Bilingual and accessible** | One i18n source; Esc closes, focus wraps, reduced-motion works on two channels, aria/title hydrate; the band and tray icons follow Windows light/dark |

Layering, startup and performance data live in [ARCHITECTURE.md](ARCHITECTURE.md); evidence and acceptance live in [VERIFICATION.md](VERIFICATION.md).

## Project highlights

<img src="assets/readme/panels.png" width="100%" alt="Three panels: VOID, AURORA and PORCELAIN">

<sub>Same devices, same moment, same 150% scale. Their sizes, grouping, figure type and separators all differ.</sub>

- **VOID · dark workbench**: Settings has a 01–08 index rail and a live preview column. The panel is a single-column instrument list with monospaced figures, a 2px red hover rule, a white pin line and a red cursor on hover.
- **AURORA · light cards**: pale cards and thin rings. The panel is a two-column white-card grid with a soft shadow and a blue pin star. Glass belongs to the widget and taskbar preview; blue appears only in rings, stars and the charging mark.
- **PORCELAIN · paper receipt**: Settings reads like a contents page. The panel is a paper-white receipt with serif figures, dotted leaders, a torn bottom edge, a total and an average.

> All three skins share the same device facts and surface rules. Changing skin in **Settings** swaps the document in place: same window, same size, same section. The panel, widget and tray menu redraw in the current skin.

<details>
<summary><b>Taskbar band: three skins × four forms</b></summary>

<img src="assets/readme/band-forms.png" width="100%" alt="Three skins × four native taskbar forms: icon plus figure, capsule, ring and dial">

<sub>1:1 crops of the real taskbar at one moment with one set of devices; top to bottom in each column: icon + figure, capsule, ring and dial.</sub>

The band is drawn natively with GDI+ in `vov-band`, in a layered window owned by the taskbar; it does not keep a WebView2 alive. The box is 32 DIP tall and chips are 26–30 DIP. It docks left by default and can be moved to the right in the tray menu, where it is always right-aligned. Both ends read the real app-button group and notification-area boundary; with less than 88 DIP free the strip hides. Up to 4 devices fit (AURORA capsules on the right fit 3 because four are wider than the 420 DIP box).

Chips are display only: they do not react to clicks or open the panel. Hovering shows a native GDI tooltip reading "name · level · state". The real band follows the Windows taskbar light/dark mode; the preview in Settings stays dark.

</details>

## Project details

<details>
<summary><b>Icon + figure: type watermark and states</b></summary>

<img src="assets/readme/chips-en.png" width="100%" alt="Taskbar chips in three skins: type-outline watermark, reading, question mark, full check and brand mark">

<sub>1:1 crops of the real 150% taskbar; zooms are NEAREST 3x. Measured state: ROG Gladius III AP 100% not connected, ROG Azoth X 87% not connected, XIBERIA T7 GT 100% full.</sub>

A chip is not just "an icon plus a percentage". The brand mark sits on the left, the figure in the middle, and a device-type outline sits behind the figure at the right end at 17% ink: mouse, keyboard, headset and gamepad each have a contour. It exists only in the icon + figure form at 21px on VOID and PORCELAIN and 20px on AURORA; capsule, ring and dial carry none.

States are first-class. Asleep keeps the last real reading, drops the trim (brand mark, arc, rule, bolt, check) to 38% and lights a hollow ring at the top-left. Full is a check, charging is a bolt; Not connected and connection timeout use neutral ink with a question mark, and Connecting shows three dots without highlighting the figure. Without a trusted level the chip shows —, never 0%. Watermark, hollow ring, bolt and check are positioned layers with no slot width, so a state change never makes a chip wider.

</details>

<details>
<summary><b>Notification area</b></summary>

<img src="assets/readme/tray-icons.png" width="72%" alt="24px tray device icons across three skins">

<img src="assets/readme/brand-marks.png" width="100%" alt="Brand marks in dark and light taskbars with four level colours">

<sub>Real 24px device icons exported from the running VOV with <code>--dump-icons</code>; zooms are NEAREST 5x.</sub>

- The app icon is a 24px ghost with a bolt and has the tooltip "Void Of Voltage · peripheral battery". Left click toggles the panel; right click opens the skinned menu.
- **Device icons are off by default.** They appear only after the per-device "Tray" switch in Settings 01 is turned on; their position is managed by Windows under "Other system tray icons". Each icon uses the brand mark as a level bar with three colours: ≤20% red, 21–50% yellow, 51–100% green. Charging adds a bolt at the top-right; the tooltip reads "name · level · state".
- Three frames: none on VOID, a thin ring on AURORA and a double square on PORCELAIN. A device without a brand mark gets the shared rounded square with a dash.
- The right-click menu has five actions: Refresh now / Start with Windows / Taskbar position (side left or right, align left, centre or right) / Settings / Exit VOV. A right-side band always keeps right alignment.

</details>

<details>
<summary><b>Brand marks</b></summary>

<img src="assets/readme/brand-marks-list.png" width="100%" alt="All 76 brand marks in dark and light taskbar ink">

<sub>76 brands in both dark and light taskbar ink; every mark comes from the same 24×24 path the product draws.</sub>

- Nine brands use official simplified marks from Simple Icons (CC0 graphic data): ROG, Logitech, Razer, SteelSeries, Xbox, PlayStation, Microsoft, Sennheiser and Poly.
- Twenty-four are traced as 24×24 monochrome silhouettes from official reference images supplied by the user: Nintendo Joy-Con, Flydigi, XIBERIA, Cherry, Corsair, ZOWIE, Kingston, Dareu, Rapoo, A4Tech, Machenike, Darmoshark, Wooting, HHKB, Realforce, IQUNIX, Langtu, Hexcore, HyperX, Turtle Beach, Edifier, iKF, 8BitDo and Alienware.
- The rest use VOV's own single-line geometric wordmark fallback generated by `tools/make-brand-monograms.mjs`. All three are manufacturer trademarks used only to indicate which brand a device belongs to; see [TRADEMARK.md](TRADEMARK.md).
- Every mark is a 24×24 path with no background, gradient or embedded bitmap; `assets/brand-svg/` provides three exports: `<id>.svg` (`fill="currentColor"`), `light/` (dark ink) and `dark/` (light ink).
- Chips, panels, Settings, widgets and the tray share one path: `app/ui/brand-marks.js` is the single source; `tools/build-band-marks.mjs` and `tools/build-tray-marks.mjs` generate the band and tray bitmaps.

</details>

<details>
<summary><b>Panel</b></summary>

- All three panels support Ctrl+K search, click-to-pin on a row or card, drag reorder and Alt+↑/↓ keyboard reorder. Pinning has no limit; the newest pin sits first, and clicking again unpins and restores the device-table position. Order is persisted.
- The panel is an overview of visible devices: it is not filtered by surface switches and does not list hidden devices. Rename (up to 32 characters), hide / restore, remove and the per-device Tray / Taskbar / Widget switches all live in **Settings 01 Devices**.
- Click outside the panel, press Esc or use its own close button. PORCELAIN's ⋯ menu offers Refresh snapshot / Close panel; Esc closes the menu first.
- Pinning changes panel order and also affects the widget's Featured-only filter and preferred device. The taskbar band keeps the device-table order, so the surfaces never fight over position.

</details>

<details>
<summary><b>Desktop widgets</b></summary>

<img src="assets/readme/widget-forms.png" width="100%" alt="Six real widget forms on the VOID skin">

<img src="assets/readme/widget-void.png" width="40%" align="right" alt="The VOID multi-device widget window">

Six forms: multi-device, ring dial, squircle, wide capsule, classic battery and light digits; three sizes S / M / L (0.8 / 1 / 1.25), up to 4 devices.

- Four placements are wired: card window (free drag), centred above the taskbar, right side of the screen, and a floating icon at the top-right. The icon mode is a fixed 80px window with a 64px badge; it ignores form and size and hides the character. Only the card can be dragged.
- Free drag snaps to an 8px grid, clamps to the work area and eases back over 8 frames when released out of bounds; position persists across restarts.
- Four built-in characters (slime, ghost, cat, robot) are drawn differently per skin: pixel type on VOID, light-band SVG on AURORA and ink line art on PORCELAIN. Custom PNG / GIF / WebP / JPEG art up to 4 MiB is supported.
- Switches: lock position, mouse click-through (the 24px grip at top-right still drags), and charging style. Transparent, borderless, never takes focus and stays out of Alt+Tab; zero frames when idle.

</details>

<details>
<summary><b>Settings, wizard and notifications</b></summary>

| Surface | Details |
| --- | --- |
| **01 Devices** | Online / asleep / hidden groups; click a name to rename (≤32 characters); per-device Tray, Taskbar and Widget switches; pin, hide / restore, remove; drag or Alt+↑/↓ to reorder |
| **02 Appearance** | Four taskbar forms, display surfaces (taskbar + tray / taskbar only / tray only), tray type badge, three skin cards, continuous / three-segment arcs, paired host name, show on every display; live taskbar preview is always dark |
| **03 Widgets** | Show on desktop, six live form thumbnails, S/M/L, all / featured, four placements, four characters and custom art, lock, back to default position, click-through, charging style |
| **04 Alerts** | Low-battery alert (on), threshold 15 / 20 / 30 (default 20), also alert when full (off), charge-start alert (on), quiet hours, defer during fullscreen games / presentations |
| **05 Reading** | Interval 1 / 5 / 15 / 30 minutes (default 5), read every minute while charging, slow down asleep devices, read-only mode (locked), Read now, readers and error line |
| **06 General** | 中文 / English, start with Windows (on), start minimised to tray, single instance (locked), check for updates on launch (on), Ctrl+K quick search, reduce motion, reset to defaults |
| **07 History** | 7 / 14 days per device; level curve with threshold; in-use drain, standby drain, estimate remaining, days recorded; empty days are not backfilled |
| **08 About** | Version, executable size, main / full-tree memory, idle CPU; read-only promise; update check and install state |
| **Setup wizard** | Choose a device → choose a method (estimate / capture / AI) → verify; estimates are marked estimated and replaced by real readings |
| **AI adapter assistant** | Open from Settings 01: pick a device → generate read-only diagnostics and a prompt → hand it to any Agent → paste the returned JSON rule → test against the live device → save; effective after Read now. The window follows the current skin: VOID dark instrument panel / AURORA light capsules / PORCELAIN printed-paper layout |
| **Notifications** | Low and full are remembered for 6 hours across restarts; the charge alert fires once per charge session. Each kind has its own switch. Quiet hours still record alerts; fullscreen alerts queue and merge after leaving fullscreen |
| **Hover label** | Native GDI popup, no resident browser; text "name · level · state", re-checks every 500 ms whether the pointer is still on the same chip, shows for at most 30 seconds at a time |
| **Windows** | Settings is one 1120×780 window with a layout per skin; changing skin swaps the document and keeps the section. Panels, Settings, widgets and menu use WebView2; the band and hover label are native windows |

</details>

<details>
<summary><b>Readers</b></summary>

Every reader lives in Rust, and protocol parsing is unit-testable without hardware. Only query reports are sent; no device settings are written.

| Path | Transport | Query and parsing |
| --- | --- | --- |
| **ASUS Omni** | ROG Azoth X / Gladius III AP and peers: 2.4G `0xFF00` keyboard and `0xFF01` mouse; wired `0x1C24` / `0x1A70` also supported | 64-byte vendor report (65 bytes wired); paired PIDs `0x1C25` / `0x1A72`, receiver `0x1ACE`; must be read with `FILE_FLAG_OVERLAPPED` |
| **ASUS Bluetooth vendor GATT** | Vendor service `FFF0` / characteristic `FFF2`; requires `OpenAsync` and uncached reads | Keyboard `12 01` and alternating `AA 55`: `byte[5]` / `byte[10]` level, `byte[8]` charge bit. Mouse `12 07`: `byte[4]` level, `byte[9]` charge bit (only 0/1 is a verdict). Known heartbeats count as alive only |
| **XIBERIA T7** | 36F9:F008, `0xFF00` | `55 65 00`, 300 ms timeout, `byte[3]` level |
| **XIBERIA T7 GT** | 36F9:F009, `0xFF90` | `55 10 01 00`, 900 ms timeout, `byte[7]` level; a link-down empty reply means on power; the charging projection follows the measured dock curve and never exceeds ≈99% |
| **Logitech HID++ 2.0** | `0x1000` / `0x1001` / `0x1004`, plus HID++ 1.0 `0x07` fallback | Byte-level parsing and unit tests; `0x1001` voltage is converted through a 13-point curve and marked estimated |
| **Windows Bluetooth battery** | Standard battery property `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}` | Accepts only devices with HID / audio profiles, an active HID collection or a peripheral-looking name; phones are left out |
| **Standard HID Battery Strength** | Any HID collection declaring a Generic Device Controls `0x0006` / `0x0020` input field | Value caps are queried, the most recent input report is read and scaled by the descriptor logical maximum; zero writes |
| **Compx 17-byte** | Exact VID:PID table (`app/data/compx.json`), including Dareu A950 Air `260D:1175` / `1174` and VXE/ATK mice (39 rows) | 17-byte output query `08 04`, answer `08/09 04`, level byte 6, charge byte 7 (0/1/2), checksum verified |
| **EVision keyboards** | `320F:5088` / `5055` (ATK/VGN/KZZI), plus the IQUNIX MQ80 candidate channel `0xFF60:0x0061` guarded by the product name | 32-byte output `04 seq 00 1A 06`, read-only power_info; level payload byte 7, charge byte 8 |
| **Airoha RACE** | Angry Miao Infinity .100R2: `0E8D:0704` receiver / `0E8D:0881` wired, `0xFF13:0x0001` | 62-byte output `06 06 80 05 5A 02 00 CF 30`; finds the `5D` answer frame for command `0x30CF` in the input report; rejects `present=0` |
| **Adapter rules (AI adapter assistant)** | User rules in `%APPDATA%\VOV\adapters.json` + built-in rules in `app/data/adapters.json` (MCHOSE K87, MCHOSE M7 Ultra) | One read-only HID query per rule (output / feature / get_feature / get_input / input), response signatures, masked level, optional charge/full flags and invert; result must be 0..=100 |
| **Headset 55-65 / 55-AA frames** | MCHOSE V9 PRO `291D:385D`, MCHOSE V9 Pro 2 `3837:6011` / R9 `3837:6013`, MCHOSE X9 `3837:6045` / V9 Turbo+ `3837:600A`, XIBERIA K03S `36F9:F016` / `10D6:4801` / `36F9:C001` | 64-byte output query `55 65 01`, `55 AA 01 00 01 00 01 0B 00` or `55 10 01`; reply carries level and state (2 discharging / 3 charging / 4 full / 26 asleep) |
| **Flydigi V1 controllers** | Flydigi Vader 4 Pro `04B4:2412` and peers under `04B4`/`04B5` PID `2410..2415`, vendor usage page `≥0xFF00` DInput interfaces | 12-byte output `05 EC`; reply byte 16 is `0xEC`; byte 12 high nibble is the state and low nibble the 20% step |
| **Sinowealth 65-byte** | Glorious Model O Wireless `258A:2022`, ThundeRobot X7s Pro/Ultra `3973:0210/0211/0214/0215` | One feature write `00 00 02 02 00 83` + read; accepts the `03 00 level charge` short layout and the `A1/A2 … 02 00 83` marker layout |
| **XIBERIA K02BS** | `10D6:4801` (product name `K02BS`) | On 2.4G it shows brand, model and type without inventing a level; Bluetooth mode uses the Windows Bluetooth battery property |
| **TickType EVO80 / EVO75** | `36B0:3002` receiver (`EVO80 2.4G` / `EVO75 2.4G`), `0xFF60:0x0061`, 33-byte reports | EVO80 tries VIA custom value 7 (`08 00 07`) first, then a PMO session (`AA 10 / 30 / 11`); EVO75 is recognised as a keyboard without inventing a level (Bluetooth uses the Windows battery property) |
| **AULA HFD / Sonix** | AULA F87 Pro V2D / MINI 60 / NOVA98 / F87 Pro V2C (AA10 33-byte); F108Pro / KB98 / F98 Pro V3 (Sonix `20 01` 33-byte) | 33-byte output query `00 AA 10 18…` or `00 20 01…21`; level at reply byte 25 / 3, charge unknown |
| **SKN / ATK A9 Plus** | SKN Qinglong 362D:D028 (Sonix 20 01); ATK A9 Plus 2.0/3.0, ATK 8K NANO, VXE R1 SE+ (373B 0xFF05 V2: 0x07 level / 0x0F charge / 0x4A identity); SKN Ultra-Link 8K / JZ M5 / VGN Dragonfly 3 (362D/391D 0xFFC1, B3 06 query) | 2.4G receiver or 64-byte vendor query; real level and available charge state |
| **HyperX** | Cloud II `03F0:0696/018B`, Cloud III `03F0:05B7/0C9D`, Cloud II Core `03F0:0995/0795`, Cloud Alpha 2 `03F0:08BE`, Pulsefire Haste 2 `03F0:0D97/0F98` | One read-only `06 FF BB 02`, `66 89` or `50 02` query; level and available charge state per model |
| **ShanWan controllers** | ShanWan `2563:0523` etc., `20BC` (product name must say ShanWan/山湾), `25F0:C131` | Recognised as gamepad only; no public battery protocol, level shown as — |
| **Dareu Jm 17-byte** | Dareu `260D` `1114 / 1117 / 1175 / 1185 / 1193 / 1261` (A950 AIR 电擎版 candidates `1185` / `1193`) and `0xFF02:0x0002` collections whose product name contains A950 | Active check `08 03` first, then battery `08 04` (level byte 6, charge enum byte 7); no longer relies on a bare Compx `08 04` |

**Reading rhythm.** The normal interval is 1 / 5 / 15 / 30 minutes, default 5. With charge boost on and a charging device, it is capped at 1 minute; when every device is asleep or unavailable it doubles, capped at 1 hour; periodic polling pauses during fullscreen games and presentations. The unified watcher runs only while charging, sleeping, transition or T7 rows exist: 250 ms with a charging row, 500 ms with keyboard/mouse activity, 2 s idle. Sleeping rows are not polled; they are re-read only on activity from that device, a device notification or a system resume. When all rows sleep it waits on a condition variable without device I/O.

**Events and consistency.** On device arrival the app debounces for 40 ms, does one full read and follows with five reads at 0 / 150 / 400 / 900 / 1800 ms. T7 transitions use a separate 0 / 80 / 160 / 320 / 640 / 1200 / 2000 ms probe. Raw Input reads only device handles and types to know which device moved; it never reads coordinates, keys or payloads. Each poll is a verdict, known heartbeat, miss or skip. A vendor level and the Windows cache are accepted only when they differ by at most 1 percentage point; on conflict the level is withheld and the last measured value kept. The charge bit always follows the device's own report.

<img src="assets/readme/status-en.png" width="100%" alt="VOV state vocabulary: Normal, Low battery, Charging, Full, Asleep, Connecting, Unavailable, Not connected, and six power states">

<sub>Seven device states (including Connecting) plus the Not-connected display overlay; PowerState is a separate six-value axis.</sub>

**Charging and power.** A device reporting "not charging" leaves Charging on that sample. Hardware without a charge bit uses rising evidence (across restarts: +1 percentage point within 6 hours while below 100%; in-memory: at least 3 samples in 30 minutes, span ≥2 minutes and +2 points), and an inferred charge must pass two samples and 60 seconds. Falling levels never produce Charging. T7 GT link-down replies mean on power; other T7 charge figures are only a curve projection marked ≈. Connecting is a transition ended only by a fresh real verdict; Not connected keeps the last real level and says "read N min ago".

</details>

<details>
<summary><b>Startup and staying resident</b></summary>

<img src="assets/readme/startup.png" width="100%" alt="One 0.9.6 launch timeline: process 18 ms, tray 30 ms, band first frame 74 ms, panel page 1049 ms, first full scan 4228 ms">

<sub>One representative 0.9.6 release launch at 150% with six devices; marks come from boot.log.</sub>

The tray and taskbar band start first: the native GDI+ band window is created at 43 ms and paints its first frame at 74 ms. The WebView2 panel is prebuilt afterwards and trims its working set at 7 seconds. The hover label is a native GDI popup too. After an Explorer restart, DPI change or side switch the band rebuilds and prefers the cached previous frame.

<img src="assets/readme/about.png" width="80%" alt="VOV Settings 08 About: version, size, memory, idle CPU and the read-only promise">

<sub>About reports main-process memory separately from the full process tree; CPU is a one-second sample scaled by logical cores.</sub>

</details>

## Quick start

| Download | Notes |
| --- | --- |
| [Latest release](https://github.com/Ysto1oarX/VOV/releases/latest) | Ships `VOV-<version>-win64.zip` (portable) and `VOV<version>.exe` (NSIS installer); unzip and run `vov.exe` for the portable build |

Windows 10 / 11 x64 with the system **WebView2 Runtime** (bundled on Windows 11; usually already installed with Edge on Windows 10).

1. Unzip the portable build, or run the installer and open `vov.exe`.
2. On first launch it scans connected peripherals; the taskbar band and tray icon appear.
3. Left-click the tray icon to toggle the panel, right-click for the menu; "Settings" in the menu or the panel gear opens Settings.
4. Use page 01 for per-device Tray / Taskbar / Widget switches, page 02 for taskbar form and skin, page 03 for widget form, size and placement.

- One instance only: launching again exits immediately instead of adding a second band.
- Start with Windows is on by default; turn it off from the tray menu or Settings 06. Uninstalling is under Settings → Apps → Void Of Voltage.
- Delete `%APPDATA%\VOV` and `%LOCALAPPDATA%\VOV` to remove preferences, notification memory, logs, band position and update staging; the portable build never removes them for you.
- Builds are not code-signed; Windows SmartScreen may show "Unknown publisher" on first run. Choose "Run anyway".

## Build from source

~~~powershell
# Working directory: app/src-tauri
cargo build --release
# Output: target/release/vov.exe (the installer script also packages the legacy target/release/deskband11lib.dll)

# Repository root: build the NSIS installer into dist/
powershell -File tools/build-installer.ps1
~~~

- Requires the Rust MSVC toolchain, Visual Studio 2022 C++ build tools, Windows 10/11 SDK, Node.js for generators and checks, and the WebView2 Runtime.
- `cargo test --workspace` covers the shell and `vov-core`, `vov-hid`, `vov-hidprobe`, `vov-band`; `node tools/linkage-check.mjs` checks the three skins, menus, preferences and i18n linkage; `node tools/verify-band-matrix.mjs` checks band geometry.
- `app/data/*.json` is generated from `design/prototypes/core.js` by `node tools/extract-data.mjs`; do not edit the generated files by hand.
- Brand and type marks: `node tools/build-band-marks.mjs`, `node tools/build-tray-marks.mjs`, `node tools/build-type-web.mjs`; they sync `app/ui/brand-marks.js` and `tools/type-glyphs.mjs` into the native renderer and tray bitmaps.
- Developer check hooks: `--boot-trace`, `--settings=<page>`, `--panel=<skin>`, `--widget=<form>`, `--band-side=left|right`, `--band-align=left|center|right`, `--band-form=chip|capsule|ring|dial`, `--dump-icons=<dir>`, `--hover-debug`, `--report`.

## Documentation

| Document | Contents |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Modules, boundaries, window gate, data flow, state machine, startup and performance |
| [VERIFICATION.md](VERIFICATION.md) | Automated checks, real-machine evidence, known gaps and acceptance |
| [CHANGELOG.md](CHANGELOG.md) | User-visible changes per version and the release process |
| [SECURITY.md](SECURITY.md) | Reporting, read-only boundary, network scope and update checks |
| [LICENSE](LICENSE) / [TRADEMARK.md](TRADEMARK.md) | GPL-3.0 code licence and brand asset boundary |
| [README.md](README.md) | Chinese documentation |

## Privacy and security

- **Read-only**: only query reports are sent; there is no UI to write lighting, DPI, polling rate, macros or firmware.
- **No administrator, service or driver**: HID queries run in the user session; the band is a native layered window owned by the taskbar.
- **Zero telemetry**: no statistics, no crash uploads, no behaviour uploads. Raw Input is used only to decide whether a device has activity worth waking for; it does not read input content.
- **Network scope**: the launch check is on by default (can be turned off). About 6 seconds after launch it requests the redirect of `github.com/Ysto1oarX/VOV/releases/latest`, then sends a HEAD request for the derived zip asset to compare its size; it falls back to the GitHub API only if that fails. Only pressing "Check for updates" downloads and installs: it runs system `curl.exe` / `tar.exe` / `cmd.exe`, checks that unpacking produced `vov.exe`, then hands over to an update script that replaces the binary and restarts. Release assets are not code-signed and the update flow does not do an independent hash or signature check.
- **Local data**: `%APPDATA%\VOV\state.json` holds preferences, the device table, names, hide / pin state, history and the log; `%APPDATA%\VOV\notify-state.json` holds low/full de-duplication memory; `%APPDATA%\VOV\pet` holds custom character art. `%LOCALAPPDATA%\VOV` holds boot / band / hover / edges / crash / hang logs, taskbar side and alignment, and update staging; the WebView2 cache is `%LOCALAPPDATA%\com.vov.desktop\EBWebView`.
- **Never does**: screenshots, chat content, other directories, device writes.

Report security issues to hyx110702@163.com; do not post credentials or private source in a public issue. See [SECURITY.md](SECURITY.md).

## License

Code is released under the [GNU General Public License v3.0](LICENSE), SPDX `GPL-3.0-only`. Modified distributions must keep the licence and copyright notices and publish the corresponding source under the same licence.

Names, logos, wordmarks, application icons and screenshots are **not licensed with the code** and remain all rights reserved; GPL does not grant trademark rights. Modified redistributions must remove and replace these brand assets; see [TRADEMARK.md](TRADEMARK.md).

**Naming**: the formal name is `Void Of Voltage`; the repository, tags, asset filenames and everyday prose use `VOV`. First mention in docs and UI says `Void Of Voltage (VOV)`, then VOV. Only legal files, the installer product name, window titles and the tray tooltip keep the formal name.

Third-party dependencies keep their own licences. Brand marks come from three kinds of graphic data: public simplified marks from Simple Icons (CC0), redraws of official reference images, and VOV's own wordmark fallbacks; all are manufacturer trademarks used only to indicate which brand a device belongs to.

---

Made by [Ysto1oarX](https://github.com/Ysto1oarX) · [GPL-3.0-only](LICENSE)
