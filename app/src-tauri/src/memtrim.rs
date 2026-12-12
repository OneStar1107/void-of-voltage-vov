//! Working-set trimming and memory accounting for this process tree.
//!
//! VOV is not one process. Tauri runs this exe, and WebView2 adds a browser
//! process plus a renderer per window; those renderers hold most of the memory
//! the user sees in Task Manager, and they are all descendants of this exe. Two
//! jobs share one walk over that tree:
//!
//! * `trim_self` / `trim_children` / `trim_tree` ask Windows to page out idle
//!   working sets (the pages fault back in on demand), and
//! * `memory_totals` adds up private and total working set over the tree, so the
//!   About page can report "main / tree" instead of only this exe.
//!
//! The descendant walk is a pure function so it can be tested without a live
//! process table. OS calls are best-effort: a process that refuses to open
//! (protected, elevated, already gone) is skipped rather than turning a probe
//! into a failure, and nothing here panics on an OS error.
//!
//! Access rights are deliberately minimal. `PROCESS_QUERY_LIMITED_INFORMATION`
//! works for a same-user process without elevation, `PROCESS_SET_QUOTA` is what
//! `SetProcessWorkingSetSizeEx` needs, and `PROCESS_VM_READ` is what
//! `GetProcessMemoryInfo` documents; the only thing this module asks Windows to
//! do is release pages the process already owns.

use std::collections::{HashMap, HashSet};

/// Descendants of `root`, sorted ascending and excluding `root` itself.
///
/// `parents` maps each process id to its parent id, the shape a tool-help
/// snapshot gives. A process is visited at most once, so a malformed parent
/// chain cannot loop forever; ids whose parent is absent from the map (a parent
/// that already exited, the system idle process) are simply unreachable.
#[cfg_attr(not(windows), allow(dead_code))] // no process table to walk off Windows; the tests still check it.
pub fn tree_from_parent_map(parents: &HashMap<u32, u32>, root: u32) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (&child, &parent) in parents {
        children.entry(parent).or_default().push(child);
    }

    let mut descendants = Vec::new();
    let mut seen = HashSet::new();
    seen.insert(root);
    let mut work = vec![root];
    while let Some(pid) = work.pop() {
        let Some(kids) = children.get(&pid) else {
            continue;
        };
        for &kid in kids {
            if seen.insert(kid) {
                descendants.push(kid);
                work.push(kid);
            }
        }
    }
    descendants.sort_unstable();
    descendants
}

/// What the process tree currently holds, in MiB.
#[derive(Clone, Copy, Debug, Default)]
pub struct TreeMemory {
    /// Private working set of this exe (the number `mem_mb` has always shown).
    pub main_private_mb: Option<f64>,
    /// Private working set summed over this exe and every descendant.
    pub tree_private_mb: Option<f64>,
    /// Working set summed over the same tree; includes shared code pages.
    pub tree_working_mb: Option<f64>,
    /// How many descendant processes the tree contains.
    pub descendants: u32,
}

/// Page this exe's own idle working set out. The pages return on demand; this
/// only gives back what the startup windows touched once.
pub fn trim_self() {
    platform::trim_self();
}

/// Page out every descendant's idle working set and return how many were
/// actually trimmed. Descendants that cannot be opened are skipped.
pub fn trim_children() -> usize {
    platform::trim_children()
}

/// Trim this exe and every descendant.
#[allow(dead_code)] // no caller yet; kept for callers that want self and renderers in one go.
pub fn trim_tree() {
    platform::trim_tree();
}

/// Measure the whole tree. `tree_*` stay `None` when a process in the tree
/// could not be read, because a partial sum would understate the real total.
pub fn memory_totals() -> TreeMemory {
    platform::memory_totals()
}

#[cfg(windows)]
mod platform {
    use std::collections::HashMap;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_INVALID_PARAMETER, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx;
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SET_QUOTA, PROCESS_VM_READ,
    };

    use super::tree_from_parent_map;
    use super::TreeMemory;

    /// `PROCESS_SET_QUOTA` is what SetProcessWorkingSetSizeEx needs on top of a
    /// same-user query handle.
    const TRIM_ACCESS: PROCESS_ACCESS_RIGHTS =
        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA;
    /// GetProcessMemoryInfo documents QUERY + VM_READ. VM_READ copies nothing
    /// out here: the counters come from the kernel process bookkeeping.
    const MEMORY_ACCESS: PROCESS_ACCESS_RIGHTS =
        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ;

    fn mib(bytes: usize) -> f64 {
        bytes as f64 / (1024.0 * 1024.0)
    }

    /// Snapshot handle: closed on drop so no error path can leak it.
    struct Snapshot(HANDLE);

    impl Snapshot {
        fn processes() -> Option<Self> {
            let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                None
            } else {
                Some(Self(handle))
            }
        }
    }

    impl Drop for Snapshot {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// Opened process handle: closed on drop, including when the trim or the
    /// counter query fails.
    struct Process(HANDLE);

    impl Process {
        fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Option<Self> {
            let handle = unsafe { OpenProcess(access, 0, pid) };
            if handle.is_null() {
                None
            } else {
                Some(Self(handle))
            }
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// Pid -> parent pid for every process the snapshot can see. `None` when the
    /// snapshot itself failed; an empty snapshot is a failure too.
    fn parent_map() -> Option<HashMap<u32, u32>> {
        let snapshot = Snapshot::processes()?;
        let mut parents = HashMap::new();
        unsafe {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot.0, &mut entry) != 0;
            while more {
                parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
                more = Process32NextW(snapshot.0, &mut entry) != 0;
            }
        }
        if parents.is_empty() {
            None
        } else {
            Some(parents)
        }
    }

    /// Private and total working set of one process, in MiB.
    fn counters(handle: HANDLE) -> Option<(f64, f64)> {
        let mut counters: PROCESS_MEMORY_COUNTERS_EX2 = unsafe { std::mem::zeroed() };
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        let ok = unsafe {
            GetProcessMemoryInfo(
                handle,
                &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX2 as *mut PROCESS_MEMORY_COUNTERS,
                counters.cb,
            )
        };
        if ok == 0 {
            return None;
        }
        Some((
            mib(counters.PrivateWorkingSetSize),
            mib(counters.WorkingSetSize),
        ))
    }

    pub fn trim_self() {
        // MAX, MAX asks Windows to trim as far as it can. Flag 0 leaves the hard
        // min/max working-set quotas alone; this is not a quota change.
        unsafe {
            let _ = SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0);
        }
    }

    pub fn trim_children() -> usize {
        let Some(parents) = parent_map() else {
            return 0;
        };
        let tree = tree_from_parent_map(&parents, std::process::id());
        let mut trimmed = 0usize;
        for pid in tree {
            let Some(process) = Process::open(pid, TRIM_ACCESS) else {
                continue;
            };
            let ok = unsafe { SetProcessWorkingSetSizeEx(process.0, usize::MAX, usize::MAX, 0) };
            if ok != 0 {
                trimmed += 1;
            }
        }
        trimmed
    }

    pub fn trim_tree() {
        trim_self();
        let _ = trim_children();
    }

    pub fn memory_totals() -> TreeMemory {
        let main = counters(unsafe { GetCurrentProcess() });
        let mut totals = TreeMemory {
            main_private_mb: main.map(|(private, _)| private),
            tree_private_mb: None,
            tree_working_mb: None,
            descendants: 0,
        };
        let Some(parents) = parent_map() else {
            return totals;
        };
        let descendants = tree_from_parent_map(&parents, std::process::id());
        totals.descendants = descendants.len() as u32;
        // Without the main process there is nothing honest to add the children
        // to, so stop and let the caller print `—`.
        let Some((mut private_sum, mut working_sum)) = main else {
            return totals;
        };
        let mut complete = true;
        for pid in descendants {
            let Some(process) = Process::open(pid, MEMORY_ACCESS) else {
                // A pid that vanished between snapshot and open holds nothing
                // any more, so the sum stays complete; any other error (access
                // denied) means the total would be short.
                if unsafe { GetLastError() } != ERROR_INVALID_PARAMETER {
                    complete = false;
                }
                continue;
            };
            match counters(process.0) {
                Some((private, working)) => {
                    private_sum += private;
                    working_sum += working;
                }
                None => complete = false,
            }
        }
        if complete {
            totals.tree_private_mb = Some(private_sum);
            totals.tree_working_mb = Some(working_sum);
        }
        totals
    }
}

#[cfg(not(windows))]
#[allow(dead_code)] // the fallbacks exist so the crate builds off Windows.
mod platform {
    use super::TreeMemory;

    pub fn trim_self() {}

    pub fn trim_children() -> usize {
        0
    }

    pub fn trim_tree() {}

    pub fn memory_totals() -> TreeMemory {
        TreeMemory::default()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::tree_from_parent_map;

    fn parent_map(pairs: &[(u32, u32)]) -> HashMap<u32, u32> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn a_lone_process_has_no_descendants() {
        let parents = parent_map(&[(100, 4)]);
        assert!(tree_from_parent_map(&parents, 100).is_empty());
    }

    #[test]
    fn children_of_children_are_all_found_once() {
        // 100 -> 200, 201; 200 -> 300.
        let parents = parent_map(&[(100, 4), (200, 100), (201, 100), (300, 200)]);
        assert_eq!(tree_from_parent_map(&parents, 100), vec![200, 201, 300]);
    }

    #[test]
    fn the_root_is_never_listed_as_its_own_descendant() {
        // A parent chain that points back at the root: 100 -> 200 -> 100.
        let parents = parent_map(&[(100, 200), (200, 100)]);
        assert_eq!(tree_from_parent_map(&parents, 100), vec![200]);
    }

    #[test]
    fn a_cycle_among_strangers_neither_hangs_nor_leaks_in() {
        let parents = parent_map(&[(100, 4), (200, 300), (300, 200)]);
        assert!(tree_from_parent_map(&parents, 100).is_empty());
    }

    #[test]
    fn a_process_cannot_be_its_own_child() {
        let parents = parent_map(&[(100, 100)]);
        assert!(tree_from_parent_map(&parents, 100).is_empty());
    }

    #[test]
    fn a_child_whose_parent_is_missing_is_not_ours() {
        // 500 parented to 400, which the snapshot no longer lists.
        let parents = parent_map(&[(100, 4), (500, 400)]);
        assert!(tree_from_parent_map(&parents, 100).is_empty());
    }

    #[test]
    fn a_root_missing_from_the_map_still_finds_its_children() {
        let parents = parent_map(&[(500, 400), (600, 500)]);
        assert_eq!(tree_from_parent_map(&parents, 400), vec![500, 600]);
    }

    #[test]
    fn the_answer_is_sorted_for_a_stable_report() {
        let parents = parent_map(&[(5, 1), (3, 1), (4, 3), (2, 1)]);
        assert_eq!(tree_from_parent_map(&parents, 1), vec![2, 3, 4, 5]);
    }
}
