//! Catalog candidates only. Paths stay local to the current scan and the Windows metadata cache.

#[cfg(any(not(windows), test))]
mod unix;
#[cfg(not(windows))]
pub(super) use unix::snapshot;
#[cfg(windows)]
pub(super) use windows::Inspector;

pub(super) struct Process {
    pub name: String,
    pub pid: u32,
    pub path: String,
    #[cfg(not(windows))]
    pub engine_data: bool,
    #[cfg(windows)]
    pub started: u64,
    #[cfg(windows)]
    pub window: super::policy::WindowKind,
}

/// Two exact companion files relative to the running image. No directory
/// listing, file contents, parent search, or names supplied by the server.
pub(super) fn engine_data(path: &str) -> bool {
    engine_files(std::path::Path::new(path), |file| {
        std::fs::symlink_metadata(file).is_ok_and(|m| m.is_file())
    })
}

fn engine_files(image: &std::path::Path, is_file: impl Fn(&std::path::Path) -> bool) -> bool {
    let (Some(parent), Some(stem)) = (image.parent(), image.file_stem().and_then(|s| s.to_str())) else {
        return false;
    };
    if !image.is_absolute() || stem.is_empty() {
        return false;
    }
    let (base, data) = if parent.ends_with("Contents/MacOS") {
        let Some(contents) = parent.parent() else { return false };
        let resources = contents.join("Resources");
        (resources.clone(), resources.join("Data"))
    } else {
        (parent.to_owned(), parent.join(format!("{stem}_Data")))
    };
    is_file(&data.join("globalgamemanagers")) || is_file(&base.join(format!("{stem}.pck")))
}

#[cfg(windows)]
mod windows {
    use super::super::policy::{self, Facts, WindowKind};
    use super::Process;
    use std::collections::{HashMap, HashSet};
    use std::time::{Duration, Instant, SystemTime};
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, INVALID_HANDLE_VALUE, LPARAM};
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindow, GetWindowThreadProcessId, IsWindowVisible, GW_OWNER,
    };

    const METADATA_TTL: Duration = Duration::from_secs(300);
    const MAX_ENTRIES: usize = 128;
    const INSPECTIONS_PER_PASS: usize = 32;

    /// A process and when it started: the id of one run of a program.
    type Instance = (u32, u64);

    struct Entry {
        facts: Facts,
        modified: Option<SystemTime>,
        expires: Instant,
        engine_data: std::sync::OnceLock<bool>,
    }

    #[derive(Default)]
    pub(in super::super) struct Inspector {
        cache: HashMap<Instance, Entry>,
        /// Instances that have shown a window; they count until the process exits.
        window_seen: HashMap<u32, (u64, WindowKind)>,
        inspected: usize,
    }

    impl Inspector {
        pub fn snapshot(&mut self, catalog: &HashSet<String>) -> Result<Vec<Process>, ()> {
            let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
            if handle == INVALID_HANDLE_VALUE {
                return Err(());
            }
            let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut candidates = Vec::new();
            let mut more = unsafe { Process32FirstW(handle, &mut entry) } != 0;
            while more {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase();
                if entry.th32ProcessID != 0 && catalog.contains(&name) && !policy::excluded("windows", &name) {
                    candidates.push((entry.th32ProcessID, name));
                }
                more = unsafe { Process32NextW(handle, &mut entry) } != 0;
            }
            unsafe { CloseHandle(handle) };
            let windows = if candidates.is_empty() {
                HashMap::new()
            } else {
                windowed_processes(&candidates)?
            };
            Ok(self.select(candidates, &windows, identify))
        }

        // One window enumeration per pass. Don't open a background process just because
        // its name is in the catalog. A previously verified window may be minimized.
        fn select(
            &mut self,
            candidates: Vec<(u32, String)>,
            windows: &HashMap<u32, WindowKind>,
            identify: impl Fn(u32) -> Option<(Instance, String)>,
        ) -> Vec<Process> {
            let mut processes = Vec::new();
            let mut live = HashSet::new();
            for (pid, name) in candidates {
                let visible = windows.get(&pid).copied();
                if visible.is_none() && !self.window_seen.contains_key(&pid) {
                    continue;
                }
                let Some(((pid, started), path)) = identify(pid) else {
                    continue;
                };
                let previous = self
                    .window_seen
                    .get(&pid)
                    .filter(|(start, _)| *start == started)
                    .map(|(_, kind)| *kind);
                let Some(window) = visible.max(previous) else { continue };
                if !policy::windows_candidate(&path, &name) {
                    continue;
                }
                live.insert((pid, started));
                processes.push(Process {
                    name,
                    pid,
                    path,
                    started,
                    window,
                });
            }
            self.cache.retain(|instance, _| live.contains(instance));
            self.window_seen
                .retain(|&pid, (started, _)| live.contains(&(pid, *started)));
            self.inspected = 0;
            processes
        }

        pub fn verify(&mut self, process: &Process, accept: impl FnOnce(&Facts, &dyn Fn() -> bool) -> bool) -> bool {
            let instance = (process.pid, process.started);
            let path = &process.path;
            if self.inspected >= INSPECTIONS_PER_PASS && !self.cache.contains_key(&instance) {
                return false;
            }
            let now = Instant::now();
            let modified = std::fs::metadata(path).and_then(|meta| meta.modified()).ok();
            let fresh = self
                .cache
                .get(&instance)
                .is_some_and(|entry| entry.expires > now && entry.modified == modified && entry.facts.path == *path);
            if !fresh {
                if self.inspected >= INSPECTIONS_PER_PASS {
                    return false;
                }
                self.inspected += 1;
                if self.cache.len() >= MAX_ENTRIES && !self.cache.contains_key(&instance) {
                    // Keep recently inspected instances, including the current game.
                    if let Some(oldest) = self
                        .cache
                        .iter()
                        .min_by_key(|(_, entry)| entry.expires)
                        .map(|(key, _)| *key)
                    {
                        self.cache.remove(&oldest);
                    }
                }
                self.cache.insert(
                    instance,
                    Entry {
                        facts: facts(path),
                        modified,
                        expires: now + METADATA_TTL,
                        engine_data: Default::default(),
                    },
                );
            }
            // The engine window can replace a splash screen before the metadata TTL expires.
            let entry = self.cache.get_mut(&instance).expect("cached process");
            entry.facts.window = process.window;
            let engine_data = || *entry.engine_data.get_or_init(|| super::engine_data(path));
            if !accept(&entry.facts, &engine_data) {
                return false;
            }
            self.window_seen.insert(process.pid, (process.started, process.window));
            true
        }
    }

    fn identify(pid: u32) -> Option<(Instance, String)> {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let mut path = vec![0u16; 1024];
        let mut length = path.len() as u32;
        let mut created = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut other = [created; 3];
        let [exited, kernel, user] = &mut other;
        let ok = unsafe {
            QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length) != 0
                && GetProcessTimes(handle, &mut created, exited, kernel, user) != 0
        };
        unsafe { CloseHandle(handle) };
        ok.then(|| {
            let started = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
            ((pid, started), String::from_utf16_lossy(&path[..length as usize]))
        })
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// The names in the file's version resource (empty where it has none).
    fn facts(path: &str) -> Facts {
        let mut facts = Facts {
            path: path.to_owned(),
            ..Default::default()
        };
        let file = wide(path);
        let size = unsafe { GetFileVersionInfoSizeW(file.as_ptr(), std::ptr::null_mut()) };
        if size == 0 {
            return facts;
        }
        let mut data = vec![0u8; size as usize];
        if unsafe { GetFileVersionInfoW(file.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
            return facts;
        }
        let query = |name: &str| -> Option<(*const u16, usize)> {
            let name = wide(name);
            let mut value = std::ptr::null_mut();
            let mut length = 0u32;
            let found = unsafe { VerQueryValueW(data.as_ptr().cast(), name.as_ptr(), &mut value, &mut length) };
            (found != 0 && length > 0).then_some((value as *const u16, length as usize))
        };
        let mut languages = Vec::new();
        if let Some((value, bytes)) = query(r"\VarFileInfo\Translation") {
            if bytes >= 4 {
                let pair = unsafe { std::slice::from_raw_parts(value, 2) };
                languages.push(format!("{:04x}{:04x}", pair[0], pair[1]));
            }
        }
        languages.extend(["040904b0", "040904e4", "04090000"].map(str::to_owned));
        let text = |field: &str| {
            languages
                .iter()
                .find_map(|language| query(&format!(r"\StringFileInfo\{language}\{field}")))
                .map(|(value, units)| {
                    let units = unsafe { std::slice::from_raw_parts(value, units) };
                    String::from_utf16_lossy(units).trim_end_matches('\0').to_owned()
                })
                .unwrap_or_default()
        };
        facts.product = text("ProductName");
        facts.description = text("FileDescription");
        facts.company = text("CompanyName");
        facts
    }

    /// Classify visible, unowned windows of catalog candidates only. No window text.
    fn windowed_processes(candidates: &[(u32, String)]) -> Result<HashMap<u32, WindowKind>, ()> {
        struct Windows {
            candidates: HashSet<u32>,
            found: HashMap<u32, WindowKind>,
        }
        unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> i32 {
            if IsWindowVisible(window) != 0 && GetWindow(window, GW_OWNER).is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(window, &mut pid);
                let windows = &mut *(found as *mut Windows);
                if windows.candidates.contains(&pid) {
                    let mut class = [0u16; 64];
                    let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
                    let kind = WindowKind::from_class(&String::from_utf16_lossy(&class[..len as usize]));
                    let best = windows.found.entry(pid).or_default();
                    *best = (*best).max(kind);
                }
            }
            1
        }
        let mut windows = Windows {
            candidates: candidates.iter().map(|(pid, _)| *pid).collect(),
            found: HashMap::new(),
        };
        let ok = unsafe { EnumWindows(Some(collect), std::ptr::addr_of_mut!(windows) as LPARAM) };
        (ok != 0).then_some(windows.found).ok_or(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_recognized_window_classes_supply_engine_evidence() {
            assert_eq!(WindowKind::from_class("UnityWndClass"), WindowKind::Engine);
            assert_eq!(WindowKind::from_class("UnrealWindow"), WindowKind::Engine);
            assert_eq!(WindowKind::from_class("Chrome_WidgetWin_1"), WindowKind::Web);
            assert_eq!(WindowKind::from_class("UnityWndClassEditor"), WindowKind::Unknown);
            assert_eq!(WindowKind::from_class("SDL_app"), WindowKind::Unknown);
        }

        #[test]
        fn engine_probe_is_limited_to_exact_companions_of_the_image() {
            use std::path::Path;
            let image = Path::new(r"D:\123\Hades.exe");
            assert!(
                super::super::engine_files(image, |file| file == Path::new(r"D:\123\Hades_Data\globalgamemanagers"))
            );
            assert!(super::super::engine_files(image, |file| file == Path::new(r"D:\123\Hades.pck")));
            assert!(!super::super::engine_files(image, |file| file == Path::new(r"D:\123\Another.pck")));
            assert!(!super::super::engine_files(Path::new("relative.exe"), |_| panic!(
                "not a local image"
            )));
        }

        #[test]
        fn background_instances_are_not_opened_and_tool_does_not_hide_the_game() {
            let mut inspector = Inspector::default();
            let candidates = (1..=70).map(|pid| (pid, "codex.exe".into())).collect();
            let windows = HashMap::from([(1, WindowKind::Web), (70, WindowKind::Engine)]);
            let selected = inspector.select(candidates, &windows, |pid| {
                let path = match pid {
                    1 => r"C:\AppData\Local\OpenAI\Codex\bin\codex.exe",
                    70 => r"D:\Games\Codex\codex.exe",
                    _ => panic!("opened a background process"),
                };
                Some(((pid, 123), path.into()))
            });
            assert_eq!(selected.len(), 1);
            assert_eq!(selected[0].pid, 70);
            assert_eq!(selected[0].window, WindowKind::Engine);
            assert_eq!(inspector.inspected, 0);
        }

        #[test]
        fn minimized_game_keeps_its_window_evidence_but_reused_pid_does_not() {
            let mut inspector = Inspector::default();
            inspector.window_seen.insert(5, (100, WindowKind::Engine));
            let mut scan = |start| {
                inspector.select(vec![(5, "game.exe".into())], &HashMap::new(), |pid| {
                    Some(((pid, start), r"C:\Games\Example\game.exe".into()))
                })
            };
            assert_eq!(scan(100)[0].window, WindowKind::Engine);
            assert!(scan(101).is_empty());
            assert!(inspector.window_seen.is_empty());
        }
    }
}
