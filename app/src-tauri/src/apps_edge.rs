//! Where the taskbar's app buttons really start and end.
//!
//! Windows 11 draws its taskbar in XAML. `ReBarWindow32` is a legacy remnant
//! that lags the real button group by one to several buttons (measured on the
//! owner's machine: four buttons still left ReBar 132 px short), so a band that
//! trusted it covered the last app icon.
//!
//! UI Automation knows the truth, but the right root matters. This module reads
//! the **`TaskbarFrame` element and its children** instead of every
//! `TasklistButtonAutomationPeer` under `Shell_TrayWnd`:
//!
//! * the frame's children are, in order, Start, the app buttons and the tray
//!   buttons - exactly the items a taskbar layout is made of. Nothing else is
//!   in that list, so no grouping heuristic can be fooled by a helper window;
//! * rooting at the frame keeps UIA out of the band's own window
//!   (`VovBandHost` is a sibling of the frame under `Shell_TrayWnd`). Walking
//!   into our own WebView-backed window from the sampler thread is how a UIA
//!   client ends up waiting on the UI thread it is trying to measure;
//! * the tray buttons tell us where the free space ends even when the taskbar
//!   has an extra button (Widgets, on a left-aligned taskbar) between the app
//!   group and the tray. That button is the strip's right boundary, not the
//!   tray.
//!
//! The sampler runs on its own MTA thread and publishes three atomics, so a
//! busy or hung shell can never block the event loop - and when the shell does
//! hang, the value goes **stale** instead of quietly wrong: after
//! [`STALE_MS`] the caller gets `None` and hides the strip rather than guessing
//! a boundary that would cover an icon. (A guessing fallback is what the
//! ReBar path did.)

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::time::Duration;

use windows::core::{BSTR, Interface};
use windows::Win32::Foundation::HWND as WinHwnd;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::{
    VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BSTR,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, TreeScope_Children,
    TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId,
    UIA_ClassNamePropertyId,
};

/// The XAML taskbar frame: the element whose children are Start, the app
/// buttons and the tray buttons.
const FRAME_CLASS: &str = "Taskbar.TaskbarFrameAutomationPeer";
/// AutomationId of the Start button inside the frame.
const START_ID: &str = "StartButton";

/// How long a sample stays usable. Long enough to ride out Explorer rebuilds
/// (which take a second or two) and a busy shell, short enough that a strip
/// that cannot see the app group any more stops drawing instead of covering it.
pub(crate) const STALE_MS: u64 = 30_000;

static LEFT: AtomicI32 = AtomicI32::new(0);
static RIGHT: AtomicI32 = AtomicI32::new(0);
static NEIGHBOR: AtomicI32 = AtomicI32::new(0);
static SAMPLED_AT: AtomicU64 = AtomicU64::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);

/// The app-button group, in physical screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AppsSpan {
    pub left: i32,
    pub right: i32,
    /// Left edge of whatever sits to the right of the group (the tray buttons,
    /// or Widgets on a left-aligned taskbar), when there is such an item.
    pub neighbor: Option<i32>,
}

/// One taskbar item, in physical screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
    pub is_start: bool,
}

impl Item {
    fn width(self) -> i32 {
        self.right - self.left
    }
    fn height(self) -> i32 {
        self.bottom - self.top
    }
}

/// Split the frame's children into the app-button group and whatever sits to
/// its right, the way a taskbar lays them out: one gap wider than half a
/// button's height separates two groups.
///
/// Pure, so the grouping is testable without a desktop. `None` when there is
/// nothing usable to measure.
pub(crate) fn split(items: &[Item]) -> Option<AppsSpan> {
    let mut usable: Vec<Item> = items
        .iter()
        .copied()
        .filter(|item| item.width() > 0 && item.height() > 0)
        .collect();
    if usable.is_empty() {
        return None;
    }
    usable.sort_by_key(|item| item.left);
    let mut heights: Vec<i32> = usable.iter().map(|item| item.height()).collect();
    heights.sort_unstable();
    let max_gap = (heights[heights.len() / 2] / 2).max(1);
    // One group boundary wherever the gap between neighbours is wider than
    // half the typical item height.
    let mut groups: Vec<Vec<Item>> = vec![vec![usable[0]]];
    for item in &usable[1..] {
        let group = groups.last_mut().expect("a group is always open");
        let reach = group.iter().map(|member| member.right).max().unwrap_or(0);
        if item.left - reach > max_gap {
            groups.push(vec![*item]);
        } else {
            group.push(*item);
        }
    }
    // The main group is the one holding Start; without a recognised Start, the
    // one with the most items.
    let main = groups
        .iter()
        .position(|group| group.iter().any(|item| item.is_start))
        .unwrap_or_else(|| {
            let mut best = 0usize;
            for (index, group) in groups.iter().enumerate() {
                if group.len() > groups[best].len() {
                    best = index;
                }
            }
            best
        });
    let group = &groups[main];
    let left = group.iter().map(|item| item.left).min()?;
    let right = group.iter().map(|item| item.right).max()?;
    let neighbor = groups
        .iter()
        .skip(main + 1)
        .flat_map(|group| group.iter())
        .map(|item| item.left)
        .min()
        .filter(|left| *left > right);
    Some(AppsSpan {
        left,
        right,
        neighbor,
    })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The last measured app-button group, or `None` when it is unknown or older
/// than [`STALE_MS`].
pub(crate) fn cached() -> Option<AppsSpan> {
    let sampled = SAMPLED_AT.load(Ordering::Relaxed);
    if sampled == 0 || now_ms().saturating_sub(sampled) > STALE_MS {
        return None;
    }
    let left = LEFT.load(Ordering::Relaxed);
    let right = RIGHT.load(Ordering::Relaxed);
    // A left-aligned taskbar puts Start at x=0, so the group legitimately starts
    // at 0; only an empty or inverted span is unusable.
    if left < 0 || right <= left {
        return None;
    }
    let neighbor = NEIGHBOR.load(Ordering::Relaxed);
    Some(AppsSpan {
        left,
        right,
        neighbor: if neighbor > right { Some(neighbor) } else { None },
    })
}

/// Start the one sampler. Idempotent; the thread exits with the process.
pub(crate) fn start() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        unsafe {
            // MTA: the documented apartment for UI Automation clients. A
            // failure here only means the first CoCreateInstance will fail;
            // the caller then treats the edge as unknown and hides.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        loop {
            if let Some(span) = sample() {
                LEFT.store(span.left, Ordering::Relaxed);
                RIGHT.store(span.right, Ordering::Relaxed);
                NEIGHBOR.store(span.neighbor.unwrap_or(0), Ordering::Relaxed);
                SAMPLED_AT.store(now_ms(), Ordering::Relaxed);
            }
            // How often this has to be right depends on the taskbar's
            // alignment. A centered bar measures the group geometrically from
            // Start's own rect, so the sample is only a cross-check and a slow
            // poll is enough (5 s, or 1.5 s once the strip is tight). A
            // left-aligned bar has no geometry to fall back on: the strip's left
            // edge *is* this number, so it is sampled at the band's own relayout
            // cadence. A new app icon can then sit under the strip for at most
            // one 500 ms round instead of up to five seconds.
            let interval = if crate::taskbar::windows_taskbar_centered() {
                let tight = crate::band_host::width_dip()
                    .map(|width| width < 360.0)
                    .unwrap_or(false);
                if tight {
                    1500
                } else {
                    5000
                }
            } else {
                500
            };
            std::thread::sleep(Duration::from_millis(interval));
        }
    });
}

fn variant_of(text: &str) -> VARIANT {
    let mut inner = VARIANT_0_0::default();
    inner.vt = VT_BSTR;
    inner.Anonymous = VARIANT_0_0_0 {
        bstrVal: std::mem::ManuallyDrop::new(BSTR::from(text)),
    };
    let mut value = VARIANT::default();
    value.Anonymous = VARIANT_0 {
        Anonymous: std::mem::ManuallyDrop::new(inner),
    };
    value
}

fn sample() -> Option<AppsSpan> {
    unsafe {
        let tray = crate::band_host::taskbar_hwnd();
        if tray == 0 {
            return None;
        }
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        // Without these the CLR-side calls inherit the default 5 s transaction
        // timeout; when Explorer is rebuilding the taskbar that is five
        // seconds of a stuck sampler per call. One second keeps the loop
        // alive and lets the staleness rule do its job.
        if let Ok(timed) = automation.cast::<IUIAutomation2>() {
            let _ = timed.SetConnectionTimeout(1000);
            let _ = timed.SetTransactionTimeout(1000);
        }
        let root = automation
            .ElementFromHandle(WinHwnd(tray as *mut std::ffi::c_void))
            .ok()?;
        let cache = automation.CreateCacheRequest().ok()?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId).ok()?;
        cache.AddProperty(UIA_ClassNamePropertyId).ok()?;
        cache.AddProperty(UIA_AutomationIdPropertyId).ok()?;
        let frame_condition = automation
            .CreatePropertyCondition(UIA_ClassNamePropertyId, &variant_of(FRAME_CLASS))
            .ok()?;
        // One call brings the frame back with its rectangle, class and id.
        let frame = root
            .FindFirstBuildCache(TreeScope_Descendants, &frame_condition, &cache)
            .ok()?;
        let condition = automation.CreateTrueCondition().ok()?;
        let children = frame
            .FindAllBuildCache(TreeScope_Children, &condition, &cache)
            .ok()?;
        let count = children.Length().ok()?;
        let mut items = Vec::with_capacity(count as usize);
        for index in 0..count {
            let Ok(element) = children.GetElement(index) else {
                continue;
            };
            let Ok(rect) = element.CachedBoundingRectangle() else {
                continue;
            };
            let is_start = element
                .CachedAutomationId()
                .map(|id| id.to_string() == START_ID)
                .unwrap_or(false);
            items.push(Item {
                left: rect.left,
                right: rect.right,
                top: rect.top,
                bottom: rect.bottom,
                is_start,
            });
        }
        split(&items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(left: i32, width: i32, height: i32, is_start: bool) -> Item {
        Item {
            left,
            right: left + width,
            top: 1528,
            bottom: 1528 + height,
            is_start,
        }
    }

    /// The owner's desktop at 150 %: Start 1180..1248, two app buttons
    /// 1248..1380, then a 723 px hole before the tray buttons at 2103.
    #[test]
    fn the_group_holding_start_is_the_app_group() {
        let items = vec![
            item(1180, 68, 72, true),
            item(1248, 66, 72, false),
            item(1314, 66, 72, false),
            item(2103, 48, 72, false),
        ];
        let span = split(&items).expect("a group");
        assert_eq!(span.left, 1180);
        assert_eq!(span.right, 1380);
        assert_eq!(span.neighbor, Some(2103));
    }

    /// A left-aligned taskbar puts Widgets between the app group and the tray.
    /// The strip must stop at Widgets, not at the tray.
    #[test]
    fn widgets_to_the_right_of_the_group_become_the_neighbor() {
        let items = vec![
            item(12, 68, 72, true),
            item(80, 66, 72, false),
            item(146, 66, 72, false),
            item(2320, 60, 72, false),
            item(2400, 48, 72, false),
        ];
        let span = split(&items).expect("a group");
        assert_eq!((span.left, span.right), (12, 212));
        assert_eq!(span.neighbor, Some(2320));
    }

    #[test]
    fn a_task_view_button_next_to_start_stays_in_the_group() {
        // Start, Task View and the app buttons sit inside one group; only the
        // wide hole before the tray splits it.
        let items = vec![
            item(600, 68, 72, true),
            item(668, 44, 72, false),
            item(712, 66, 72, false),
            item(2400, 48, 72, false),
        ];
        let span = split(&items).expect("a group");
        assert_eq!((span.left, span.right), (600, 778));
    }

    #[test]
    fn without_a_start_button_the_largest_group_wins() {
        let items = vec![
            item(100, 40, 72, false),
            item(900, 66, 72, false),
            item(966, 66, 72, false),
            item(2400, 48, 72, false),
        ];
        let span = split(&items).expect("a group");
        assert_eq!((span.left, span.right), (900, 1032));
    }

    #[test]
    fn nothing_right_of_the_group_means_no_neighbor() {
        let items = vec![item(1180, 68, 72, true), item(1248, 66, 72, false)];
        let span = split(&items).expect("a group");
        assert_eq!(span.neighbor, None);
    }

    /// A left-aligned taskbar starts its group at x=0. Treating that as "no
    /// sample" is what hid the strip on the owner's left-aligned test.
    #[test]
    fn a_group_that_starts_at_the_screen_edge_is_still_a_group() {
        let items = vec![item(0, 83, 72, true), item(83, 66, 72, false)];
        let span = split(&items).expect("a group");
        assert_eq!((span.left, span.right), (0, 149));
    }

    #[test]
    fn empty_rectangles_are_ignored() {
        let items = vec![
            Item {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                is_start: true,
            },
            item(1180, 68, 72, true),
            item(1248, 66, 72, false),
        ];
        let span = split(&items).expect("a group");
        assert_eq!((span.left, span.right), (1180, 1314));
        assert!(split(&[]).is_none());
    }
}