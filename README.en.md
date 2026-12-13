<div align="center">

# Void Of Voltage

**Every peripheral's battery, right on the taskbar. Read-only, no admin, no service, zero telemetry.**

[Demo](#demo) · [Quick start](#quick-start) · [Capabilities](#capabilities) · [Three skins](#three-skins) · [Taskbar box](#taskbar-box-contract) · [Recognition](#recognition-and-reading) · [Settings](#settings-wizard-notifications-hover) · [Verification](#verification) · [Docs](#documentation-map) · [中文](README.md)

![release](https://img.shields.io/github/v/release/OneStar1107/void-of-voltage-vov?label=release&color=FF002C)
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

| Capability | What was actually built | Evidence you can check |
| --- | --- | --- |
| **Four taskbar forms** | Icon + number, capsule, ring, dial; each skin has its own dimensions and drawing; fits fewer devices instead of clipping | Real captures of 3 skins × 4 forms; native band window 43–92 ms (0.9.4.1.0.1) |
| **Taskbar box contract** | The band fills the taskbar content strip; chips sit flush with Start and leave 2px to the tray, the right strip is right-aligned only, and a crowded taskbar drops devices or hides the band | In effect from 0.9.4.1.0.4; rules in [the next section](#taskbar-box-contract) |
| **Three tray icon skins** | Brand mark as a progress fill, three level bands, charge bolt, blank base without a reading; white ink on dark, black ink on light | `--dump-icons` exports real 24px bitmaps from a running VOV |
| **Three panel structures** | VOID instrument list / AURORA card grid / PORCELAIN receipt; same search, pin, rename, hide and surface switches | 308×480 / 396×460 / 320×320 at 150% on real hardware |
| **Six widget forms** | Multi, ring, squircle, capsule, battery, digits; S/M/L and four placements | All six are real widget-page iframes, not mockups |
| **Real read-only reads** | ASUS Omni, XIBERIA T7 / T7 GT, Logitech HID++ 2.0, Windows Bluetooth battery; queries only | Five devices on this machine: Falchion X, Gladius III AP, T7 GT, Xbox controller, FlyDigi BS2 Pro |
| **Six states + two transitions** | Normal / low / charging / full / asleep / unknown; plus connecting / disconnected | `status.png` covers eight words; a missing read is — |
| **Eight settings pages** | Devices / Appearance / Widgets / Alerts / Reading / General / Stats / About; writes immediately, no Save button | All three skins share 1120×780; a skin swap only swaps the document: AURORA/PORCELAIN 64–65 ms, VOID first frame 152 ms (0.9.2.4.0) |
| **Follows Windows light/dark** | Taskbar strip and tray icons re-ink live; panels and settings keep their skin | The same icon captured on dark and light taskbars |
| **Bilingual and accessible** | One i18n set for three skins; Esc closes, focus wraps, reduced motion has two channels, aria/title are hydrated | 305 / 305 i18n keys; 120 focusable controls wrap front-to-back |
| **Idle cost** | The native band no longer keeps a WebView2 surface; zero frames at rest | 0.52% idle CPU on one core (0.9.4.1.0.3 baseline; a click runs a 16 ms raise burst, nothing at rest) |

## Three skins

<img src="assets/readme/panels.png" width="100%" alt="VOID, AURORA and PORCELAIN panels">

<sub>The same devices, the same moment, the same 150% scaling. Width, grouping, numerals and rules all differ.</sub>

### VOID · dark workbench

- A 01–08 index rail on the left, live preview on the right; monospaced numerals, small caps, a 2px red tick.
- The panel is a single-column instrument list: wireframe device icon, large numeral, pin/hide only on hover.
- The taskbar chip is 26 DIP with a 17% type watermark; capsule 26 DIP, ring 28 DIP, dial 30 DIP.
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

> All three share the same `RP` device truth and surface rules. A skin swap only swaps the document: no window rebuild, no jump, no white flash, and the current section is kept.

## Taskbar box contract

0.9.4.1.0.4 turns the taskbar strip into an explicit box and fixes three boundary problems: flush edges, z-order, and space.

- **The box is the taskbar content strip**: 32 DIP high. The Windows 11 taskbar is 48 DIP thick with 8 DIP above and below, so the content strip is exactly 32 DIP; at 150% that is 48px, centered vertically.
- **Chips sit flush with the control they face**: in left mode the box runs from the taskbar's left edge + 8 DIP to the Start button's left edge, and the chips end on Start. In right mode from the real app-button right edge + 8 DIP to 2px before TrayNotifyWnd, leaving a 2px optical gap between the rail ink and the "show hidden icons" border. The old 0/21px gutter (150%) is now 2px on the right and 2px on the left (Start's own 1px border).
- **The right strip is right-aligned only**: the right side is fixed to right alignment and defaults to it; the menu no longer offers centre/left there, and an old saved value is rewritten at startup. The left strip still offers left / centre / right and defaults to right.
- **Z-order**: the band is a non-topmost transparent overlay owned by Shell_TrayWnd (owner = the taskbar, band 1), not a topmost window. In 0.9.4.1.0.3 the topmost flag made Windows promote the taskbar into the higher MOGO band, which no third-party topmost window can beat; every Start/tray/calendar click covered the strip and the watchdog had to win it back, producing the blink or the long disappearance. Without topmost the band and taskbar stay in the same band; a click starts a 16 ms × 800 ms re-raise burst for the taskbar animation, and geometry is checked every 500 ms. The band is rebuilt with the taskbar after an Explorer restart.
- **Space**: on a centered taskbar the app-button right edge is the mirror of Start (left + right − Start.left). A left-aligned taskbar reads the real children of the accessibility tree's taskbar frame instead (Start → app buttons → tray), so both edges and any button sitting right of the group come from there; `ReBarWindow32` is measured 1–2 buttons short and is no longer used. **When that sample is unknown the band hides** instead of guessing. The band drops 4 → 3 → 2 → 1 devices as the strip narrows; below 88 DIP (exactly one chip) it hides completely and clears its hit rectangles, then returns when the space does.
- **Fullscreen**: nothing is painted while a real fullscreen window is in front — either the shell reports its own fullscreen state (D3D exclusive, presenter view) or the foreground window equals a whole monitor and carries no caption or frame. The desktop, the taskbar and VOV's own windows never count. The band is back about 29 ms after the fullscreen window goes away.
- **The shell's "fullscreen" claim needs a guard**: a full-width, borderless 96 px topmost window glued to the bottom edge (the shape of a dock) makes `SHQueryUserNotificationState` report a fullscreen app, so a desk with such a bar used to lose the strip entirely. The shell's answer now only counts while the foreground window covers 90 % of its monitor on both axes.
- **Third-party taskbars / docks**: when the Windows bar is not on screen (replaced by a cosmetic dock, or auto-hidden and not revealed), the strip docks on the bottom bar instead — the right end for a right-side strip, the left end for a left one, at most three plates, 8 DIP from each edge. A screen-wide bar keeps the strip **inside** its end padding; a floating dock gets the strip **just above** it (4 DIP gap) so its icon row is never covered. With no such bar the strip does not draw at all rather than float over the desktop.
- **Never painted over fullscreen content**: on entering a fullscreen video or game the strip hides first and re-decides about 12 ms later, so a frame of chips can no longer sit on top of the video; Alt-Tab no longer blinks it.
- **It only moves when the scene really changed**: the text caret (every keystroke), a taskbar click, a desktop click, a desktop refresh, maximise/restore and Alt-Tab no longer blink the strip — none of them is a scene change. Three things must hold at once: the foreground window **itself** moved at least 8 px, it is the window and not the caret or a child control, and it could actually cover the strip. Same click-and-type run, 46 s: the strip used to vanish for **43 frames**, now **0**.
- **Fullscreen switches land in one frame**: instead of re-checking the screen state every 0.5 s, the band now reacts to the shell's own notifications (foreground change, window geometry change, minimise/restore). Measured on the same machine, windowed ↔ fullscreen: hide **35–60 ms** (was 561 ms) and return **36–72 ms** (was 590 ms) — that lag was the flicker.
- **Three skins × four forms, one contract**: VOV measures the box against the taskbar's own windows and places it with a top-level transparent overlay; the skin only draws type, brand marks, waterline and state trim inside the box. No skin may change the box size.

In-box dimensions per form (DIP; 1 DIP = 1px at 100%; slot width by VOID / AURORA / PORCELAIN):

| Form | Draws | Single slot (VOID / AURORA / PORCELAIN) | Height |
| --- | --- | --- | --- |
| Icon + number (chip) | Brand mark + numeral + unit; a 17% type-outline watermark sits behind the figure in all three skins | 74 / 78 / 78 | 26 |
| Capsule | Brand mark + numeral + state + level bar | 92 / 112 / 88 | 26 |
| Ring | One arc + centered numeral | 28 | 28 |
| Dial | Ticks + needle + centered numeral | 30 | 30 |

Measured samples (2560×1600 @150%, 3 devices):

- Right side + right alignment, 4 app buttons: box 1458..2104 (646×48 px = 430.7×32 DIP); chips 189.8..430.7 DIP, rail ink ends at 2103; the UIA "show hidden icons" button starts at 2103, gap 0.
- Left side + right alignment: box 12..1179 (1167×48 px = 778×32 DIP); chips end at 778 DIP, Start is 1180..1248, gap 2px.
- 20 / 25 real app buttons (re-measured for 0.9.4.1.0.5): the free strip shrinks by 33 px per button; widths 362 / 340 / 318 DIP draw 4 chips, 296 / 274 / 252 draw 3, 230 / 208 / 186 / 164 draw 2, 142 / 120 / 98 draw 1, and the next step (76 DIP < 88 DIP) logs `hide:`, clears the hits and leaves the window invisible. Closing apps widens the strip and the chips come back step by step.
- Fullscreen (0.9.4.1.0.5 hardware): a 2560×1600 borderless window in front logs `hide: a fullscreen window owns the screen (quns=2)`; the four chips are back within 0.5 s of it closing.
- Real game fullscreen (0.9.4.1.0.6): 《枪神纪》 in its "fullscreen window" mode (`LaunchUnrealUWindowsClient`, rect 0,0,2560,1600, style 0x94080000) logs `hide: ... (quns=Some(2) shell=1 window=1 large=1)` — both signals fire; minimising it brings the strip back within one second.
- Left strip, three alignments (0.9.4.1.0.6): box 12..1080 (712 DIP); left alignment starts the row at x=0, centred puts the first plate at 242 (= (712−228)/2), right alignment ends the row at 712 (the app group's left edge). None covers an icon.
- Auto-hide (0.9.4.1.0.6): bar off-screen at `trayTop=1598` hides the strip (`vis=False`); moving the pointer to the bottom edge brings the bar back at 112 ms and the strip at 348 ms (236 ms later); leaving hides both again, with only two state changes in a 40 ms sample (no flicker).
- Synthetic dock (0.9.4.1.0.6): a 2560×96 bottom bar with twelve centred fake icons — with the taskbar hidden the strip logs `place: anchor=dock region=2188..2548` (360 px = 240 DIP, 12 px from the right edge, vertically centred); left side gives `region=12..372`; the screenshot shows three plates fully clear of the icons.
- Fullscreen switch latency (0.9.4.1.0.7): a WinForms window growing in place from 900×600 to 2560×1600 — 0.6 hid at 561 ms and returned at 590 ms; 0.7 hides at 35 ms and returns at 36 ms (debug); the installed build measured 43 / 72 / 60 / 61 ms (16 ms sampling, same machine, same script).
- Floating dock (0.9.4.1.0.7): a 900×110 dock floating 40 px above the bottom edge gives `place: anchor=dock region=1358..1718 taskbar_top=1450 taskbar_h=110`, strip at y=1396 (6 px above the dock's top edge), fully clear of its eight icons.
- Left-aligned taskbar (0.9.4.1.0.5 hardware): app group 0..479 (Start at the far left), box 491..2102 = 1074 DIP with four chips against the tray; ten more apps move the group to 0..1073 and the box to 1085..2102, so the chips always keep 12 px clear of the group.

**How to check**: `band.log` `place:` lines print the box in px and DIP; `cargo test -p vov-band` covers boundary assertions for 3 skins × 4 forms × 3 alignments.

- Left or right side, left/center/right alignment; up to 4 devices, fewer plates instead of clipping or overlapping.
- The box is re-checked every 1.5 seconds; a frame is drawn only when the window really moves or resizes, so idle stays at zero frames.
- The chip is display-only and does not respond to clicks. Hover is driven by a dedicated low-level mouse hook and the label reads name · level · state.
- An absent read is —; a sleeping chip keeps its last level, dims and shows a hollow ring. It never invents 0%.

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

<img src="assets/readme/tray-theme.png" width="100%" alt="Tray icons under dark and light taskbars">

<sub>The same icon on dark and light taskbars, including the three level colors. White ink does not disappear on a light bar.</sub>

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

Environment: Windows 11, 2560×1600 @150%, release build, three connected devices, marks from `--boot-trace` and `band.log` (0.9.4.1.0.1):

| Mark | Measured | Note |
| --- | --- | --- |
| Process create → `run()` | 18–55 ms | Windows loads the exe / DLLs / runtime |
| Tray icon | 30–40 ms | One native `Shell_NotifyIcon` |
| Band window | 43–92 ms | Native `CreateWindowEx`; pixels ready in 22–57 ms |
| Band attached to the taskbar | 1.08–1.35 s | Waiting for Explorer's first layout receipt, not VOV drawing |
| First new reading | 0.75–0.89 s | Device reply; a sleeping device is slower |
| Widget window | 0.9–1.0 s | Built after the band, so it does not race for the first WebView2 |
| Private working set, whole tree | 94.2 MiB | 8 s after launch; the native band saves 25.7 MiB over the WebView band |
| Idle CPU | 0.07% | 20 logical cores; `band.log` gained 0 lines in 15 s |

- The band is a GDI+ layered window; three skins × four forms are all drawn natively. After a skin swap, side switch, DPI change or Explorer restart it paints the previous frame at once, then updates: cache hit 7 ms, 0 repaints.
- Creating or re-attaching the native band unbinds its IME context (`hIMC 0x34e106ed → 0x0`), so an input method never injects into a window that only shows battery levels.
- These are warm-cache consecutive launches. The first launch after a reboot also pays disk and logon-storm time; see [PERFORMANCE.md](PERFORMANCE.md).

## Quick start

| Download | Best for |
| --- | --- |
| [VOV installer](https://github.com/OneStar1107/void-of-voltage-vov/releases/latest) (`VOV0.9.4.1.0.4.exe`) | Start-menu launch after install; per-user, no admin |
| [Portable zip](https://github.com/OneStar1107/void-of-voltage-vov/releases/latest) (`VOV-0.9.4.1.0.4-win64.zip`) | Unzip anywhere and run `vov.exe` |

Windows 10 / 11 x64 with the system **WebView2** runtime (bundled with Windows 11; usually present on Windows 10 through Edge).

1. Run the installer or unzip the portable build.
2. Double-click `vov.exe`; the first launch scans attached peripherals and the taskbar/tray appear.
3. Right-click the tray → Settings, or left-click the tray to open the panel.
4. On settings 01 choose tray / taskbar / widget per device; on 02 choose the taskbar form, position and skin.
5. Start with Windows is on the tray menu or settings 06.

- One instance only: a second launch exits immediately, so there are never two taskbar bands.
- Uninstall from Settings → Apps. The program folder and Start-menu entry are removed; `%APPDATA%\VOV` keeps preferences and names. Delete that folder for a clean slate.
- The installer is not code-signed, so SmartScreen may show "Unknown publisher" on another PC; "Run anyway" is expected.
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

The final 0.9.4.1.0.4 release build was checked with:

~~~powershell
cargo test --workspace
node tools/linkage-check.mjs
~~~

| Check | Result |
| --- | --- |
| `cargo test --workspace` | 106 + 26 + 187 + 37 + 9 = **365 passed, 0 failed** |
| `node tools/linkage-check.mjs` | **20 / 20 passed** (305 / 305 i18n keys) |
| `cargo check -p vov` | Passed |

- Flush: the right chips' rail ink ends at 2101 with the "show hidden icons" border at 2103, a 2px optical gap; on the left it ends at 1178 against Start at 1180, also 2px.
- Z-order: the band and Shell_TrayWnd are both in band 1 and `GetWindow(band, GW_OWNER) = Shell_TrayWnd`; 16 ms sampling during Start, tray, clock and app-icon clicks found no covered sample; the band is still there after an Explorer restart.
- Space: 90 DIP still draws one chip; 76 DIP hides the band and clears its hits; closing the apps restores it. The centered formula, the 88 DIP threshold, the fullscreen rule, the UIA grouping and its staleness rule all have unit tests.
- Forms/skins: real captures of 3 skins × 4 forms × dark; three skins on a light taskbar; compared one by one with the settings VOVBand preview.
- Hover: real cursor on a chip shows "ROG Falchion X · 76% · Asleep" directly above it; moving away hides it.
- Visual evidence: three skins × Devices / Appearance / Widgets / Panels; the screenshot list and timeline are in [VERIFICATION.md](VERIFICATION.md).

**Not verified**: dual monitors, non-150% DPI, real screen-reader speech, real-human rapid clicking, Windows 10 hardware, Logitech HID++ hardware; no real third-party dock is installed here (verified with a same-shape synthetic bar, and a dock whose icons sit at the right end can still be covered); 《枪神纪》's "windowed" and "exclusive fullscreen" modes need the in-game menu, and the game ignores injected mouse/keyboard input (Raw Input), so those two were covered with a window that switches to fullscreen in place while "fullscreen window" was measured on the real game; the UIA app-button edge was measured only on this machine's Windows 11 26H2.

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

Third-party dependencies keep their own licenses. Brand marks come from Simple Icons (CC0 graphic data) and remain the trademarks of their owners; they are used only to say which brand a device belongs to.

---

Made by [OneStar1107](https://github.com/OneStar1107) · [GPL-3.0-only](LICENSE)
