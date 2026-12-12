<div align="center">

# Void Of Voltage

**Every peripheral's battery, right on the taskbar. Read-only, no admin, no service, zero telemetry.**

[Demo](#demo) · [Quick start](#quick-start) · [Capabilities](#capabilities) · [Three skins](#three-skins) · [Recognition](#recognition-and-reading) · [Docs](#documentation-map) · [Verification](#verification) · [中文](README.md)

![release](https://img.shields.io/github/v/release/OneStar1107/void-of-voltage-vov?label=release&color=FF002C)
![platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-2563EB)
![stack](https://img.shields.io/badge/Tauri%202-Rust-4F46E5)
![license](https://img.shields.io/badge/license-Personal%201.0-8A8A93)
![readonly](https://img.shields.io/badge/read--only-no%20device%20writes-37D67A)
![telemetry](https://img.shields.io/badge/telemetry-zero-37D67A)

<img src="assets/readme/hero.png" width="100%" alt="VOV three skins: VOID, AURORA and PORCELAIN device pages">

<sub>VOID / AURORA / PORCELAIN: one device truth, three structures, not three recolours.</sub>

</div>

---

## What it is

VOV puts the battery level of your mouse, keyboard, headset and controller where you already look: the taskbar, the notification area, a desktop widget, and a panel that opens in place.

It only sends query reports. It never writes lighting, DPI, polling rate or macros. It installs no service and no driver, asks for no administrator rights, ships zero telemetry, and stays offline except for the update check you allow.

One process, four surfaces:

| Surface | What you see | How the three skins differ |
| --- | --- | --- |
| **Taskbar strip** | Up to 4 devices, four forms, left or right side | Slot width, typography, brand marks, rules, rings and dials are redrawn per skin |
| **Tray** | App icon plus opt-in per-device icons; name · level · state tooltip | Three device-icon frames: plain / thin ring / double square |
| **Panel** | Search, pin, rename, hide, per-device surface switches | Single-column instrument list / two-column glass grid / paper receipt |
| **Desktop widget** | Six forms, three sizes, four placements, pets and a charge animation | Each form has its own material and type in each skin |

Settings collects all of it into 8 pages. The wizard covers devices without a public protocol. The tray menu keeps five items.

## Demo

<img src="assets/readme/demo.gif" width="100%" alt="Three skins: devices, appearance (taskbar forms), widgets">

<sub>Nine frames, all from real 0.9.4.0.1.4 windows: three skins × Devices / Appearance / Widgets. No composited UI.</sub>

| Frame | What to look at |
| --- | --- |
| VOID · Devices | Single-column instruments, mono numerals, 2px red tick, live preview |
| VOID · Appearance | Four taskbar forms, placement, tray type badge, skin cards |
| VOID · Widgets | Six real iframe previews |
| AURORA · Devices | Glass cards, two-column grid, hairline ring, no hard rules |
| AURORA · Appearance | Capsule / ring / dial, three-segment arc, taskbar strip |
| AURORA · Widgets | Six forms under light glass |
| PORCELAIN · Devices | Paper receipt, serif numerals, double rules, dotted rules, torn edge |
| PORCELAIN · Appearance | PLATE 01 forms, ink waterline, skin cards |
| PORCELAIN · Widgets | Six forms on paper |

## Capabilities

| Capability | What was actually built |
| --- | --- |
| **Four taskbar forms** | Icon + number, capsule, ring, dial; each skin has its own dimensions and drawing; fits fewer devices instead of clipping |
| **Three tray icon skins** | Brand mark as a progress fill, three level bands, charge bolt, blank base without a reading; white ink on dark, black ink on light |
| **Three panel structures** | VOID instrument list / AURORA card grid / PORCELAIN receipt; same search, pin, rename, hide and surface switches |
| **Six widget forms** | Multi, ring, squircle, capsule, battery, digits; S/M/L and four placements |
| **Real read-only reads** | ASUS Omni, XIBERIA T7 / T7 GT, Logitech HID++ 2.0, Windows Bluetooth battery; queries only |
| **State vocabulary** | Normal / low / charging / full / asleep / connecting / unknown / disconnected; an absent read is —, never 0% |
| **Hot-plug and sleep** | HID arrival is read at once; 2.4G channels fall asleep by sampling cadence; a wake shows the last read first |
| **Eight settings pages** | Devices / Appearance / Widgets / Alerts / Reading / General / Stats / About; writes immediately, no Save button |
| **Follows Windows light/dark** | Taskbar strip and tray icons re-ink live; panels and settings keep their skin |
| **Bilingual and accessible** | One i18n set for three skins; Esc closes, focus wraps, reduced motion has two channels, aria/title are hydrated |

## Three skins

<img src="assets/readme/panels.png" width="100%" alt="VOID, AURORA and PORCELAIN panels">

<sub>The same devices, the same moment, the same 150% scaling. Width, grouping, numerals and rules all differ.</sub>

### VOID · dark workbench

- A 01–08 index rail on the left, live preview on the right; monospaced numerals, small caps, a 2px red tick.
- The panel is a single-column instrument list: wireframe device icon, large numeral, pin/hide only on hover.
- The taskbar chip is 22px with a 17% type watermark; capsule 20px, ring 24px, dial 26px.
- Built for long stares at data: low-contrast ground, only numbers and state take ink.

### AURORA · light glass

- A two-column card grid with hairline edges, soft shadows and no hard dividers; blue appears only in rings, stars and charge.
- The panel is a two-column device grid: icon, large numeral, name, with search and a tool row underneath; a third device drops to the second row.
- The taskbar uses a capacitive capsule, a three-segment arc ring and a ticked dial; the settings page right side is a real taskbar preview.
- Built for light desktops: grouping by space, not by lines.

### PORCELAIN · paper receipt

- Paper white, serif numerals, a double frame, dotted rules, a torn edge and a date; it reads like a freshly printed battery receipt.
- The panel is a 320×320 receipt: device rows, total/average, tool row; state words sit in a fixed right column.
- The taskbar chip is a brand mark, a serif numeral and an ink rule directly underneath; PLATE 01 is its specimen.
- Built for people who like print: no glow, no gradient, only ink and margin.

> All three share the same <code>RP</code> device truth and surface rules. A skin swap only swaps the document: no window rebuild, no jump, no white flash, and the current section is kept.

## Taskbar strip

Four forms, one set of dimensions per skin:

| Form | Draws | Slot (VOID / AURORA / PORCELAIN) | Height |
| --- | --- | --- | --- |
| Icon + number | Brand mark + numeral + unit; VOID adds a type watermark | 62 / 65 / 66 px | 22 px |
| Capsule | Brand mark + numeral + state + level bar | 78 / 96 / 74 px | 20 px |
| Ring | One arc + centred numeral | 24 px | 24 px |
| Dial | Ticks + needle + centred numeral | 26 px | 26 px |

- Left or right side, left/centre/right alignment; up to 4 devices, fewer plates instead of clipping or overlapping.
- Layout is re-checked at most every 6 seconds; zero frames when nothing changes.
- The chip is display-only and does not respond to clicks. Hover is driven by a dedicated low-level mouse hook and the label reads name · level · state.
- An absent read is —; a sleeping chip keeps its last level, dims and shows a hollow ring. It never invents 0%.

## Tray

<img src="assets/readme/tray-icons.png" width="72%" alt="Three skins' real 24px tray device icons: plain, thin ring, double square">

<sub>Real 24px icons exported from a running VOV with <code>--dump-icons</code>, dark taskbar. Keyboard, mouse and headset.</sub>

<img src="assets/readme/tray-theme.png" width="100%" alt="Tray icons under dark and light taskbars">

<sub>The same icon on dark and light taskbars, including the three level colours. White ink does not disappear on a light bar.</sub>

- The app icon is a 24px ghost + bolt. Device icons use the brand mark as the progress bar.
- Three level bands: ≤20% red, 21–50% amber, 51–100% green. Charging shrinks the mark to 18px and floats a bolt top-right.
- No reading: only the base is painted and the tooltip says —. Unknown brands use a rounded square + dash.
- Three skins, three frames: VOID plain, AURORA thin ring, PORCELAIN double square.
- Device icons start in the Windows overflow area and can be enabled per device on settings 01; the tooltip is always name · level · state.
- The right-click menu has five items: Refresh now / Start with Windows / Taskbar position / Settings / Quit. It follows the saved skin.

## Panel

- **VOID**: 308×480, single column, wireframe icon + large numeral; pin/hide on hover.
- **AURORA**: 396×460, two-column cards, search, stars, device icons; a third device drops to the second row.
- **PORCELAIN**: 320×320, paper receipt, device rows, total/average, tool row.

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
- Four placements: card window / centred above the taskbar / right screen edge / top-right floating number. Fixed placements cannot be dragged.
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
| **Hover label** | Name · level · state in each skin's ink; driven by the low-level hook, not DOM hover |
| **Tray menu** | Five items, follows the saved skin; AURORA/PORCELAIN card heights are tuned so the last item is never clipped |

> Whether a system notification appears depends on Windows notification settings, Do Not Disturb and full-screen state. VOV sends it; it does not claim it was shown.

## Recognition and reading

VOV only sends query reports. All four read paths live in Rust, and every protocol parser can be unit-tested without hardware:

| Path | Device / transport | Query and evidence | Verified here |
| --- | --- | --- | --- |
| **ASUS Omni** | ROG Falchion X / Gladius III AP, 2.4G; <code>0xFF00</code> keyboard, <code>0xFF01</code> mouse | 14-byte vendor report; paired PIDs <code>0x1C25</code> / <code>0x1A72</code>; must read with <code>FILE_FLAG_OVERLAPPED</code>, <code>HidD_GetInputReport</code> returns all zeroes on these channels | Both channels stable on this machine |
| **XIBERIA T7** | 36F9:F008, <code>0xFF00</code> | <code>55 65 00</code>, 300 ms timeout, byte[3] level | Real hardware |
| **XIBERIA T7 GT** | 36F9:F009, <code>0xFF90</code> | <code>55 10 01 00</code>, 900 ms timeout, byte[7] level; <code>55 10 01 08 00 64 36 00</code> (link down) means the dock or USB cable is powering it | Real hardware, 100%, matches the official HUB |
| **Logitech HID++ 2.0** | <code>0x1000</code> / <code>0x1001</code> / <code>0x1004</code> | Byte-level parser and unit tests | No Logitech hardware here; **not verified on hardware** |
| **Windows Bluetooth battery** | Standard Bluetooth battery property <code>{104EA319-6EE2-4701-BD47-8DDBF425BBE5}</code> | Only HID / audio-profile devices, or devices whose name looks like a peripheral; phones are excluded | FlyDigi BS2 Pro / Xbox controller |

**Cadence**

- Normal 1 / 5 / 15 / 30 minutes; charging rows 1 minute; all asleep doubles the interval.
- The two ASUS channels are polled separately: 500 ms while you use the mouse or keyboard, 2 s idle.
- HID arrival / removal is read at once, then followed up at 0 / 250 / 700 / 1500 / 3500 / 7000 ms.
- A 2.4G channel with four silent passes (about 2 s at the fast cadence) is called asleep; the slow cadence uses three passes + 45 s of silence.
- A sleeping chip keeps its last level and dims; a wake shows the last read first, then the new read replaces it.

<img src="assets/readme/status.png" width="100%" alt="VOV state vocabulary: normal, low, charging, full, asleep, connecting, unknown, disconnected">

<sub>State is the context of a reading, not decoration. Without a trustworthy read the number is —, never 0%.</sub>

**Charging detection**: a device that says "not charging" leaves charging/full on that same sample. Hardware without a charge pin is inferred from a rise of at least 1 percentage point within six hours, with at least two samples at least 60 s apart. Three minutes without new evidence voids the conclusion. A falling level never produces "charging".

## Startup and performance

<img src="assets/readme/startup.png" width="100%" alt="VOV cold-start timeline: process, tray, band window, band chips, first new read">

<sub>Release, 150%, five devices, one complete boot.log trace. The band's first frame uses the last known read.</sub>

Measured on this machine (0.9.4.0.1.4, range over three launches):

| Mark | Measured | Decided by |
| --- | --- | --- |
| Process created → <code>run()</code> | 18–55 ms | Windows loading the exe / DLLs / runtime |
| Tray icon | 30–40 ms | One native <code>Shell_NotifyIcon</code> |
| Band window | 356–397 ms | The first WebView2 window |
| Band chips | 461–538 ms | Cached snapshot + first page frame |
| Widget window | 0.9–1.0 s | Built after the band, avoiding the first WebView2 |
| First new reading | 0.75–0.89 s | Device reply time; sleeping devices take longer |

0.9.4.0.1.4 changed four things:

1. **Cached first frame**: <code>RP</code> keeps the last display-only snapshot in the local WebView profile; the band and widget paint before the bootstrap IPC answers.
2. **Band first**: panel prebuild and widget build wait for <code>band-paint</code> / <code>band-attached</code> instead of competing for the first WebView2.
3. **Earlier ordering**: tray and band are scheduled first; notification seeding, autostart reconciliation, theme watch and the mouse hook move behind them.
4. **Diagnostics**: <code>--boot-trace</code> now records <code>process-age</code>, separating Windows loading from VOV's own work.

<img src="assets/readme/about.png" width="70%" alt="VOV About page: version 0.9.4.0.1.4, 12.1 MB image, 8.4 MB resident, 0.16% idle CPU, 0 network requests, 0 writes">

<sub>The About page puts version, image size, resident memory, idle CPU, background requests and device writes on the surface; the numbers come from a live <code>vov_app_metrics</code> sample.</sub>

**The honest boundary**: the tray is already in the millisecond range. The band is still bounded by the first WebView2 window. Getting the band below 150 ms means rendering the first frame natively (GDI/D2D) for three skins × four forms, which is a second renderer. This release did not half-do it; the reasons, options and expected gain are in [PERFORMANCE.md](PERFORMANCE.md).

## Quick start

| Download | Best for |
| --- | --- |
| [VOV installer](https://github.com/OneStar1107/void-of-voltage-vov/releases/latest) (<code>VOV0.9.4.0.1.4.exe</code>) | Start-menu launch after install; per-user, no admin |
| [Portable zip](https://github.com/OneStar1107/void-of-voltage-vov/releases/latest) (<code>VOV-0.9.4.0.1.4-win64.zip</code>) | Unzip anywhere and run <code>vov.exe</code> |

Windows 10 / 11 x64 with the system **WebView2** runtime (bundled with Windows 11; usually present on Windows 10 through Edge).

1. Run the installer or unzip the portable build.
2. Double-click <code>vov.exe</code>; the first launch scans attached peripherals and the taskbar/tray appear.
3. Right-click the tray → Settings, or left-click the tray to open the panel.
4. On settings 01 choose tray / taskbar / widget per device; on 02 choose the taskbar form, position and skin.
5. Start with Windows is on the tray menu or settings 06.

- One instance only: a second launch exits immediately, so there are never two taskbar bands.
- Uninstall from Settings → Apps. The program folder and Start-menu entry are removed; <code>%APPDATA%\VOV</code> keeps preferences and names. Delete that folder for a clean slate.
- The installer is not code-signed, so SmartScreen may show "Unknown publisher" on another PC; "Run anyway" is expected.
- The updater only accepts the GitHub HTTPS release and the <code>VOV-&lt;version&gt;-win64.zip</code> layout; download, replace and restart all happen inside VOV.

## Build from source

~~~powershell
# working directory: app/src-tauri
cmd /c "E:\sdk-nuget\build-vov.bat build --release"
# output: target/release/vov.exe + deskband11lib.dll next to it
npx @tauri-apps/cli build --bundles nsis
~~~

- Requires the Rust MSVC toolchain, Visual Studio 2022 C++ build tools and the Windows 10/11 SDK.
- <code>cargo test --workspace</code> covers the shell and <code>vov-core</code>; <code>vov-core</code> has no Tauri dependency and can be tested alone.
- The data contract is <code>app/data/*.json</code>, generated from <code>design/prototypes/core.js</code> by <code>tools/extract-data.mjs</code>; do not edit it by hand.
- Local acceptance hooks: <code>--boot-trace</code>, <code>--settings=&lt;page&gt;</code>, <code>--panel=&lt;skin&gt;</code>, <code>--widget=&lt;form&gt;</code>, <code>--dump-icons=&lt;dir&gt;</code>, <code>--report</code>.

## Verification

Every release at least runs:

~~~powershell
cargo test --workspace
node tools/linkage-check.mjs
~~~

- <code>linkage-check.mjs</code> is a 15-point linkage gate: i18n parity, every device page subscribes to <code>vov://state</code>, <code>chipShow/widgetShow</code> is judged only in <code>rp.js</code>, the three settings/widget/menu/panel surfaces offer the same actions, every preference is written and read, every tooltip state has a colour, and a missing file fails immediately.
- Startup: <code>vov.exe --boot-trace --autostart</code>, then read <code>%LOCALAPPDATA%\VOV\boot.log</code>.
- Tray icons: <code>vov.exe --dump-icons=&lt;dir&gt;</code> exports the real 24px bitmaps.
- Visual evidence: three skins × Devices / Appearance / Widgets / Panels; screenshots and the timeline are in [VERIFICATION.md](VERIFICATION.md).

**Not verified**: dual monitors, non-150% DPI, real screen-reader speech, real-human rapid clicking, Windows 10 hardware, Logitech HID++ hardware. Known differences are listed in [VERIFICATION.md](VERIFICATION.md).

## Documentation map

| Document | Content |
| --- | --- |
| [CHANGELOG.md](CHANGELOG.md) | User-visible changes only, per release |
| [PERFORMANCE.md](PERFORMANCE.md) | Startup timeline, what changed, the WebView2 floor, next steps |
| [VERIFICATION.md](VERIFICATION.md) | Commands, evidence, unverified items |
| [SECURITY.md](SECURITY.md) | Vulnerability reports, read-only boundary, update checks |
| [RELEASING.md](RELEASING.md) | Version, build, package, tag, release |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Current layout, module boundaries, window gate, data flow |
| [LICENSE](LICENSE) / [TRADEMARK.md](TRADEMARK.md) | Personal-use licence and brand-asset boundary |

## Privacy and security

- **Read-only**: query reports only; no lighting, DPI, polling-rate, macro or firmware writes.
- **No admin, no service, no driver**: HID queries run in the current user session; the taskbar band is a Deskband child of Explorer.
- **Zero telemetry**: no analytics, no crash upload, no background network requests.
- **The only network call**: one GitHub Release API check at launch (can be turned off) and the manual "Check for updates" that downloads our own <code>win64.zip</code>.
- **Data stays local**: <code>%APPDATA%\VOV\state.json</code> keeps preferences, names, hidden/pinned state, logs and notification memory. Delete the folder to clear it.
- **What it never does**: screenshot, read chats, scan other folders, or write device settings.

Report a security issue to hyx110702@163.com; do not put credentials or private source in a public issue. See [SECURITY.md](SECURITY.md).

## License

Code is under the [VOV Personal Use Licence 1.0](LICENSE): personal, non-commercial use only; no redistribution or organisational use. The name, logo, wordmark, app icon and screenshots are not part of the code licence; see [TRADEMARK.md](TRADEMARK.md). Commercial licensing: hyx110702@163.com.

Third-party dependencies keep their own licences. Brand marks come from Simple Icons (CC0 graphic data) and remain the trademarks of their owners; they are used only to say which brand a device belongs to.

---

Made by [OneStar1107](https://github.com/OneStar1107) · [VOV Personal Use Licence 1.0](LICENSE)
