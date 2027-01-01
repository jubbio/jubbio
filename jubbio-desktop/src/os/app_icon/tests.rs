use super::*;

pub(super) struct Scratch(pub(super) std::path::PathBuf);

impl Scratch {
    pub(super) fn new() -> Self {
        static INDEX: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "jubbio-icon-fixture-{}-{}",
            std::process::id(),
            INDEX.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        for entry in fs::read_dir(&self.0).unwrap().flatten() {
            let _ = fs::remove_file(entry.path());
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn invalid_or_missing_choice_never_loads_a_user_asset() {
    let dir = Scratch::new();
    assert_eq!(read(&dir.0), Choice::Classic);
    let path = dir.0.join(PREF);
    for raw in [b"../secret.ico" as &[u8], b"violet\0", b"violet\n", &[255; 64]] {
        fs::write(&path, raw).unwrap();
        assert_eq!(read(&dir.0), Choice::Classic);
    }
}

#[test]
fn commits_only_after_a_successful_device_write_and_restores_default() {
    let dir = Scratch::new();
    let state = AtomicU8::new(0);
    for icon in [Choice::Ocean, Choice::Coral, Choice::Violet, Choice::Classic] {
        save(&dir.0, icon, &state).unwrap();
        assert_eq!(read(&dir.0), icon);
        assert_eq!(state.load(Ordering::Acquire), icon as u8);
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    let bad = dir.0.join("blocked");
    fs::write(&bad, b"file").unwrap();
    assert!(save(&bad, Choice::Violet, &state).is_err());
    assert_eq!(state.load(Ordering::Acquire), Choice::Classic as u8);
    assert_eq!(fs::read(&bad).unwrap(), b"file");
}

#[test]
fn selectable_previews_have_a_distinct_rounded_tile_and_visible_mark() {
    let mut seen = std::collections::HashSet::new();
    for icon in Choice::ALL {
        let bytes = icon.png(96).expect("built-in asset");
        let frame = image::load_from_memory(&bytes).unwrap().into_rgba8();
        assert_eq!(frame.dimensions(), (96, 96));
        assert_eq!(frame.get_pixel(0, 0).0[3], 0);
        assert!(seen.insert(frame.get_pixel(48, 8).0));
        let opaque = frame.pixels().filter(|p| p.0[3] > 240).count();
        assert!(opaque > 7500);
        let varied = frame
            .pixels()
            .filter(|p| p.0[3] > 240 && p.0[..3].iter().all(|v| *v > 230))
            .count();
        if icon != Choice::Classic {
            assert!(varied > 600);
        }
    }
    assert!(Choice::Ocean.png(0).is_none());
    assert!(Choice::Ocean.png(257).is_none());
}
