//! The running processes, and on Windows what is known about the ones that look like games.

#[cfg(windows)]
pub(super) use windows::Inspector;

/// The names of the running processes.
#[cfg(not(windows))]
pub(super) fn names() -> Result<Vec<String>, ()> {
    // A Flatpak sandbox has its own process-number space: `ps` there lists only the app's own processes, never the
    // games, and Flathub allows no way out of it. Failing keeps the scanner from reporting "nothing is running".
    if crate::platform::flatpak() {
        return Err(());
    }
    let mut command = std::process::Command::new("ps");
    command.args(["-eo", "comm"]);
    let output = command.output().map_err(|_| ())?;
    if !output.status.success() {
        return Err(());
    }
    Ok(process_names(&String::from_utf8_lossy(&output.stdout), cfg!(target_os = "macos")))
}

#[cfg(any(not(windows), test))]
fn process_names(output: &str, macos: bool) -> Vec<String> {
    const MACOS_SYSTEM_LIBRARY: &str = "/System/Library/";
    output
        .lines()
        .skip(1)
        .filter_map(|line| {
            let line = line.trim();
            if macos {
                // Check the path before taking the basename: iCloud's bird shares its name with a game.
                if line.get(..MACOS_SYSTEM_LIBRARY.len()).is_some_and(|prefix| prefix.eq_ignore_ascii_case(MACOS_SYSTEM_LIBRARY)) {
                    return None;
                }
                Some(line.rsplit('/').next().unwrap_or(line))
            } else {
                Some(line)
            }
        })
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::process_names;

    #[test]
    fn macos_icloud_bird_cannot_match_avenger_bird() {
        let output = "COMM\n/System/Library/PrivateFrameworks/iCloudDriveCore.framework/Versions/A/Support/bird\n";

        assert!(process_names(output, true).is_empty());
    }

    #[test]
    fn macos_keeps_bird_from_a_game_bundle() {
        let output = "COMM\n/Applications/Avenger Bird.app/Contents/MacOS/Bird\n";

        assert_eq!(process_names(output, true), ["Bird"]);
    }

    #[test]
    fn linux_keeps_the_process_name() {
        assert_eq!(process_names("COMMAND\nBird.x86_64\n", false), ["Bird.x86_64"]);
    }
}

#[cfg(windows)]
mod windows {
    use super::super::policy::{self, Facts};
    use std::collections::{HashMap, HashSet};
    use std::time::{Duration, Instant, SystemTime};
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT};
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
        IsIconic, IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
    };

    const METADATA_TTL: Duration = Duration::from_secs(300);
    const UNREADABLE_TTL: Duration = Duration::from_secs(30);
    const MAX_ENTRIES: usize = 128;
    const INSPECTIONS_PER_PASS: usize = 32;

    #[derive(Clone, Debug)]
    pub(in super::super) struct Process {
        pub pid: u32,
        pub name: String,
    }

    /// A process and when it started: the id of one run of a program.
    type Instance = (u32, u64);

    struct Entry {
        facts: Option<Facts>,
        modified: Option<SystemTime>,
        expires: Instant,
    }

    #[derive(Default)]
    pub(in super::super) struct Inspector {
        cache: HashMap<Instance, Entry>,
        /// Instances that have shown a window; they count until the process exits.
        window_seen: HashSet<Instance>,
        inspected: usize,
    }

    pub(in super::super) struct Verified {
        pub instance_key: String,
        pub foreground: bool,
    }

    impl Inspector {
        pub fn snapshot(&mut self) -> Result<Vec<Process>, ()> {
            let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
            if handle == INVALID_HANDLE_VALUE {
                return Err(());
            }
            let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut processes = Vec::new();
            let mut more = unsafe { Process32FirstW(handle, &mut entry) } != 0;
            while more {
                let end = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
                if entry.th32ProcessID != 0 {
                    processes.push(Process {
                        pid: entry.th32ProcessID,
                        name: String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase(),
                    });
                }
                more = unsafe { Process32NextW(handle, &mut entry) } != 0;
            }
            unsafe { CloseHandle(handle) };
            let live: HashSet<u32> = processes.iter().map(|process| process.pid).collect();
            self.cache.retain(|instance, _| live.contains(&instance.0));
            self.window_seen.retain(|instance| live.contains(&instance.0));
            self.inspected = 0;
            Ok(processes)
        }

        fn inspect(&mut self, pid: u32) -> Option<(Instance, &Facts)> {
            let (instance, path) = identify(pid)?;
            let modified = std::fs::metadata(&path).and_then(|meta| meta.modified()).ok();
            let now = Instant::now();
            let fresh = self.cache.get(&instance).is_some_and(|entry| entry.expires > now && entry.modified == modified);
            if !fresh {
                if self.inspected >= INSPECTIONS_PER_PASS {
                    return None;
                }
                self.inspected += 1;
                // a network path is never read
                let facts = (!path.starts_with(r"\\")).then(|| facts(&path));
                let ttl = if facts.is_some() { METADATA_TTL } else { UNREADABLE_TTL };
                if self.cache.len() >= MAX_ENTRIES {
                    self.cache.clear();
                }
                self.cache.insert(instance, Entry { facts, modified, expires: now + ttl });
            }
            let facts = self.cache.get(&instance).and_then(|entry| entry.facts.as_ref())?;
            Some((instance, facts))
        }

        /// Best-effort game name hint for a catalogued process name, using the same metadata cache.
        pub fn hint_for(&mut self, processes: &[&Process]) -> Option<String> {
            for process in processes {
                let Some((_, facts)) = self.inspect(process.pid) else { continue };
                if let Some(hint) = policy::hint_name(facts) {
                    return Some(hint);
                }
            }
            None
        }

        /// The first of these processes that passes `accept` and has shown a window, preferring the foreground one.
        pub fn verify(&mut self, processes: &[&Process], accept: impl Fn(&Facts) -> bool) -> Option<Verified> {
            let mut windowed = None;
            let fg = foreground_pid();
            let mut fallback = None;
            for process in processes {
                let Some((instance, facts)) = self.inspect(process.pid) else { continue };
                if !accept(facts) {
                    continue;
                }
                // background tools in a game library pass the file checks too: a game has a window
                if !self.window_seen.contains(&instance) {
                    if !windowed.get_or_insert_with(windowed_processes).contains(&instance.0) {
                        continue;
                    }
                    self.window_seen.insert(instance);
                }
                let is_foreground = fg == Some(instance.0);
                let verified = Verified {
                    instance_key: format!("{}:{}", instance.0, instance.1),
                    foreground: is_foreground,
                };
                if is_foreground {
                    return Some(verified);
                }
                if fallback.is_none() {
                    fallback = Some(verified);
                }
            }
            fallback
        }
    }

    fn identify(pid: u32) -> Option<(Instance, String)> {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let mut path = vec![0u16; 1024];
        let mut length = path.len() as u32;
        let mut created = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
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
        let mut facts = Facts { path: path.to_owned(), ..Default::default() };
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
                .find_map(|language| {
                    let (value, units) = query(&format!(r"\StringFileInfo\{language}\{field}"))?;
                    let units = unsafe { std::slice::from_raw_parts(value, units) };
                    let text = String::from_utf16_lossy(units).trim_end_matches('\0').trim().to_owned();
                    (!text.is_empty()).then_some(text)
                })
                .unwrap_or_default()
        };
        facts.product = text("ProductName");
        facts.description = text("FileDescription");
        facts.company = text("CompanyName");
        facts
    }

    fn foreground_pid() -> Option<u32> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        (pid != 0).then_some(pid)
    }

    /// The processes that own a visible top-level non-tool window with non-trivial dimensions.
    fn windowed_processes() -> HashSet<u32> {
        unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> i32 {
            if IsWindowVisible(window) != 0 && GetWindow(window, GW_OWNER).is_null() {
                let ex_style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
                if (ex_style & WS_EX_TOOLWINDOW) == 0 {
                    let iconic = IsIconic(window) != 0;
                    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    let sized = GetWindowRect(window, &mut rect) != 0
                        && (rect.right - rect.left) >= 64
                        && (rect.bottom - rect.top) >= 64;
                    if iconic || sized {
                        let mut pid = 0;
                        GetWindowThreadProcessId(window, &mut pid);
                        if pid != 0 {
                            (*(found as *mut HashSet<u32>)).insert(pid);
                        }
                    }
                }
            }
            1
        }
        let mut found = HashSet::new();
        unsafe { EnumWindows(Some(collect), std::ptr::addr_of_mut!(found) as LPARAM) };
        found
    }
}
