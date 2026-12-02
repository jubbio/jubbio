//! The battery outside Windows: `pmset` on macOS, the power supply files of the kernel on Linux.

/// `(percent, charging)`, `None` on a machine without a battery.
#[cfg(not(windows))]
pub fn read() -> Option<(u8, bool)> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("pmset").args(["-g", "batt"]).output().ok()?;
        parse_pmset(&String::from_utf8_lossy(&output.stdout))
    }
    #[cfg(target_os = "linux")]
    {
        for entry in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
            let path = entry.path();
            if std::fs::read_to_string(path.join("type")).ok()?.trim() != "Battery" {
                continue;
            }
            let percent: u8 = std::fs::read_to_string(path.join("capacity")).ok()?.trim().parse().ok()?;
            let status = std::fs::read_to_string(path.join("status")).unwrap_or_default();
            return Some((percent.min(100), matches!(status.trim(), "Charging" | "Full")));
        }
        None
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// `Now drawing from 'Battery Power'` / `-InternalBattery-0 (id=…)\t87%; charging; 1:23 remaining present: true`.
#[cfg(any(target_os = "macos", test))]
fn parse_pmset(text: &str) -> Option<(u8, bool)> {
    let line = text.lines().find(|line| line.contains("InternalBattery"))?;
    let percent: u8 = line.split('%').next()?.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    let status = line.split(';').nth(1)?.trim();
    Some((percent.min(100), matches!(status, "charging" | "charged" | "finishing charge")))
}

#[cfg(test)]
mod tests {
    use super::parse_pmset;

    #[test]
    fn reads_the_percentage_and_charging_state() {
        let text = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=4653155)\t87%; charging; 1:23 remaining present: true\n";
        assert_eq!(parse_pmset(text), Some((87, true)));
        let text = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t9%; discharging; 0:40 remaining present: true\n";
        assert_eq!(parse_pmset(text), Some((9, false)));
        assert_eq!(parse_pmset("Now drawing from 'AC Power'\n"), None);
    }
}
