//! The true right edge of the taskbar's app buttons.
//!
//! Windows 11's XAML taskbar does not expose the real button group as a Win32
//! child. `ReBarWindow32` is a legacy remnant that lags the group by one to
//! several buttons: measured on the owner's machine, two buttons put ReBar at
//! 66 px while the group ended 66 px later, and four buttons still left ReBar at
//! 132 px while the group ended at 1446. Using it as the band's left boundary is
//! what let the chips cover the last app icon in image 4.
//!
//! UI Automation reports one `Taskbar.TaskListButtonAutomationPeer` per running
//! app. The sampler runs on its own MTA thread, so a busy shell can never block
//! the event loop; the band only reads one AtomicI32. When UIA is unavailable
//! the reader falls back to the old ReBar rect, which errs on the safe side for
//! a right-aligned row (the band starts a little too far left, but the chips
//! still end at the tray).

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::HWND as WinHwnd;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::{VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4, VARIANT};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_BoundingRectanglePropertyId,
    UIA_ButtonControlTypeId, UIA_ClassNamePropertyId, UIA_ControlTypePropertyId,
};

/// The right edge in physical pixels, or 0 before the first sample / when UIA
/// is unavailable. Read on the event loop; written by the sampler thread.
static EDGE: AtomicI32 = AtomicI32::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);

/// The last measured right edge of the app-button group, in physical pixels.
pub(crate) fn cached() -> i32 {
    EDGE.load(Ordering::Relaxed)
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
            // the band keeps using ReBarWindow32.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        loop {
            if let Some(edge) = sample() {
                EDGE.store(edge, Ordering::Relaxed);
            }
            // The edge only matters when the free strip is getting tight. With a
            // wide strip (the common two-to-four-app desktop) a 5 s safety poll
            // is enough and costs almost nothing; below 360 DIP, where one more
            // app button can reach the chips, sample with the geometry watchdog.
            let tight = crate::band_host::width_dip()
                .map(|width| width < 360.0)
                .unwrap_or(false);
            std::thread::sleep(Duration::from_millis(if tight { 1500 } else { 5000 }));
        }
    });
}

fn sample() -> Option<i32> {
    unsafe {
        let tray = crate::band_host::taskbar_hwnd();
        if tray == 0 {
            return None;
        }
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let root = automation
            .ElementFromHandle(WinHwnd(tray as *mut std::ffi::c_void))
            .ok()?;
        let mut value = VARIANT::default();
        let mut inner = VARIANT_0_0::default();
        inner.vt = VT_I4;
        inner.Anonymous = VARIANT_0_0_0 {
            lVal: UIA_ButtonControlTypeId.0,
        };
        value.Anonymous = VARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(inner),
        };
        let condition = automation
            .CreatePropertyCondition(UIA_ControlTypePropertyId, &value)
            .ok()?;
        // One cross-process call instead of one per element: the cache request
        // asks UIA to bring the rectangle and class name back with the tree walk.
        // This is what keeps a 1.5 s sample under a millisecond of CPU once warm.
        let cache = automation.CreateCacheRequest().ok()?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId).ok()?;
        cache.AddProperty(UIA_ClassNamePropertyId).ok()?;
        let found = root
            .FindAllBuildCache(TreeScope_Descendants, &condition, &cache)
            .ok()?;
        let count = found.Length().ok()?;
        let mut max = 0i32;
        for index in 0..count {
            let Ok(element) = found.GetElement(index) else {
                continue;
            };
            let Ok(class) = element.CachedClassName() else {
                continue;
            };
            if class.to_string() != "Taskbar.TaskListButtonAutomationPeer" {
                continue;
            }
            let Ok(rect) = element.CachedBoundingRectangle() else {
                continue;
            };
            max = max.max(rect.right);
        }
        if max > 0 {
            Some(max)
        } else {
            None
        }
    }
}
