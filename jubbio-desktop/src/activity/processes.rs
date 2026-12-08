//! The running processes, and on Windows what is known about the ones that look like games.

#[cfg(windows)]
pub(super) use windows::Inspector;

/// The names of the running processes.
#[cfg(target_os = "macos")]
pub(super) fn names() -> Result<Vec<String>, ()> {
    let mut command = std::process::Command::new("ps");
    command.args(["-eo", "comm"]);
    let output = command.output().map_err(|_| ())?;
    if !output.status.success() {
        return Err(());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(1)
        .map(|line| {
            let line = line.trim();
            // macOS prints the whole path
            line.rsplit('/').next().unwrap_or(line).to_owned()
        })
        .filter(|name| !name.is_empty())
        .collect())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(super) use linux::snapshot;

/// Linux reads `/proc` itself. `ps -eo comm` cut every name to 15 bytes (`rocketleague.exe` became
/// `rocketleague.ex`), named Wine and Proton games after their loader and listed the processes of
/// every account and the kernel's own threads, so the wrong games were matched and real ones missed.
#[cfg(all(unix, not(target_os = "macos")))]
mod linux {
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    #[derive(Clone, Debug, PartialEq)]
    pub(in super::super) struct Process {
        pub pid: u32,
        /// Lower case file name of the program: `hades.exe` for a Wine game, `factorio` for a native one.
        pub name: String,
        /// The program's path as the process knows it (a Windows path for a Wine game), when readable.
        pub path: Option<String>,
        /// Started by Wine or Proton.
        pub windows: bool,
    }

    /// Loaders and helpers of Wine and Proton: the program they run is in the command line.
    const WINE_LOADERS: [&str; 6] = ["wine", "wine64", "wine-preloader", "wine64-preloader", "wineloader", "wine64-loader"];

    pub(in super::super) fn snapshot() -> Result<Vec<Process>, ()> {
        let me = std::fs::metadata("/proc/self").map_err(|_| ())?.uid();
        let own_pid = std::process::id();
        let mut processes = Vec::new();
        for entry in std::fs::read_dir("/proc").map_err(|_| ())?.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
            if pid == own_pid {
                continue;
            }
            let dir = entry.path();
            // only this account's programs are played by this account
            if entry.metadata().map(|meta| meta.uid()).ok() != Some(me) {
                continue;
            }
            if let Some(process) = read(pid, &dir) {
                processes.push(process);
            }
        }
        Ok(processes)
    }

    fn read(pid: u32, dir: &Path) -> Option<Process> {
        let cmdline = std::fs::read(dir.join("cmdline")).ok()?;
        // kernel threads and zombies have no command line
        if cmdline.iter().all(|byte| *byte == 0) {
            return None;
        }
        let args: Vec<String> = cmdline
            .split(|byte| *byte == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect();
        let exe = std::fs::read_link(dir.join("exe")).ok().map(|path| {
            // a program that was replaced while running reads as "/path (deleted)"
            path.to_string_lossy().trim_end_matches(" (deleted)").to_owned()
        });
        let comm = std::fs::read_to_string(dir.join("comm")).ok().map(|text| text.trim().to_owned());
        identify(pid, exe.as_deref(), &args, comm.as_deref())
    }

    /// What a process is, from its executable, its arguments and its (shortened) `comm` name.
    pub(super) fn identify(pid: u32, exe: Option<&str>, args: &[String], comm: Option<&str>) -> Option<Process> {
        let exe_name = exe.map(file_name).filter(|name| !name.is_empty());
        let loader = exe_name.as_deref().is_some_and(|name| WINE_LOADERS.contains(&name));
        let argv0 = args.first().map(String::as_str).unwrap_or_default();
        let windows_program = |arg: &str| {
            let lower = arg.to_lowercase();
            lower.ends_with(".exe") || lower.contains(":\\")
        };
        // Wine: `argv[0]` is the Windows path of the program ("C:\Games\Foo\foo.exe"); a loader that
        // still has its own name first carries the program in the next argument.
        let windows_path = if windows_program(argv0) {
            Some(argv0)
        } else if loader {
            args.iter().skip(1).map(String::as_str).find(|arg| windows_program(arg))
        } else {
            None
        };
        if let Some(path) = windows_path {
            let name = file_name(path);
            if name.is_empty() {
                return None;
            }
            return Some(Process { pid, name, path: Some(path.to_owned()), windows: true });
        }
        if loader {
            // wineserver and friends
            return None;
        }
        let name = exe_name
            .or_else(|| (!argv0.is_empty()).then(|| file_name(argv0)))
            .or_else(|| comm.map(str::to_lowercase))
            .filter(|name| !name.is_empty())?;
        Some(Process { pid, name, path: exe.map(str::to_owned), windows: false })
    }

    /// Lower case last part of a Unix or Windows path.
    fn file_name(path: &str) -> String {
        path.rsplit(['/', '\\']).next().unwrap_or(path).trim().to_lowercase()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn args(list: &[&str]) -> Vec<String> {
            list.iter().map(|arg| arg.to_string()).collect()
        }

        #[test]
        fn wine_and_proton_games_are_named_after_their_program_not_the_loader() {
            let game = identify(
                7,
                Some("/home/me/.steam/steam/steamapps/common/Proton 9.0/files/bin/wine64-preloader"),
                &args(&["Z:\\home\\me\\Games\\RocketLeague\\Binaries\\Win64\\RocketLeague.exe", "-nomovie"]),
                Some("RocketLeague.ex"),
            )
            .unwrap();
            assert_eq!(game.name, "rocketleague.exe");
            assert!(game.windows);
            assert!(game.path.unwrap().ends_with("RocketLeague.exe"));

            let loaded = identify(8, Some("/usr/bin/wine64"), &args(&["wine64", "C:\\Foo\\foo.exe"]), None).unwrap();
            assert_eq!(loaded.name, "foo.exe");
            assert_eq!(identify(9, Some("/usr/bin/wineserver"), &args(&["/usr/bin/wineserver"]), None).unwrap().name, "wineserver");
            assert!(identify(10, Some("/usr/bin/wine64-preloader"), &args(&["wine64-preloader"]), None).is_none());
        }

        #[test]
        fn native_programs_keep_their_whole_name() {
            let game = identify(
                11,
                Some("/home/me/Games/Factorio/bin/x64/factorio-headless-server"),
                &args(&["./factorio-headless-server"]),
                Some("factorio-headle"),
            )
            .unwrap();
            assert_eq!(game.name, "factorio-headless-server");
            assert!(!game.windows);
            // without a readable executable the command line still has the whole name
            assert_eq!(identify(12, None, &args(&["/opt/game/averylonggamename"]), Some("averylonggamena")).unwrap().name, "averylonggamename");
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::super::policy::Facts;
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
        EnumWindows, GetWindow, GetWindowThreadProcessId, IsWindowVisible, GW_OWNER,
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

        /// The first of these processes that passes `accept` and has shown a window.
        pub fn verify(&mut self, processes: &[&Process], accept: impl Fn(&Facts) -> bool) -> Option<Verified> {
            let mut windowed = None;
            for process in processes {
                let Some((instance, path)) = identify(process.pid) else { continue };
                let modified = std::fs::metadata(&path).and_then(|meta| meta.modified()).ok();
                let now = Instant::now();
                let fresh = self.cache.get(&instance).is_some_and(|entry| entry.expires > now && entry.modified == modified);
                if !fresh {
                    if self.inspected >= INSPECTIONS_PER_PASS {
                        continue;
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
                if !self.cache.get(&instance).and_then(|entry| entry.facts.as_ref()).is_some_and(&accept) {
                    continue;
                }
                // background tools in a game library pass the file checks too: a game has a window
                if !self.window_seen.contains(&instance) {
                    if !windowed.get_or_insert_with(windowed_processes).contains(&instance.0) {
                        continue;
                    }
                    self.window_seen.insert(instance);
                }
                return Some(Verified { instance_key: format!("{}:{}", instance.0, instance.1) });
            }
            None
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

    /// The processes that own a visible top-level window (.NET's `MainWindowHandle`).
    fn windowed_processes() -> HashSet<u32> {
        unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> i32 {
            if IsWindowVisible(window) != 0 && GetWindow(window, GW_OWNER).is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(window, &mut pid);
                (*(found as *mut HashSet<u32>)).insert(pid);
            }
            1
        }
        let mut found = HashSet::new();
        unsafe { EnumWindows(Some(collect), std::ptr::addr_of_mut!(found) as LPARAM) };
        found
    }
}
