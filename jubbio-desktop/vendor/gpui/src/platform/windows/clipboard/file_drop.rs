use std::{ffi::OsString, os::windows::ffi::OsStringExt};
use windows::Win32::{
    Foundation::HGLOBAL,
    UI::Shell::{DragQueryFileW, HDROP},
};

/// # Safety
/// The clipboard or OLE medium must own a live CF_HDROP for the entire call.
/// DragQueryFileW takes the handle itself. Dereferencing a fixed allocation
/// would instead pass DROPFILES.pFiles (usually 0x14) as an address.
pub(crate) unsafe fn with_file_names(global: HGLOBAL, mut visit: impl FnMut(OsString)) {
    if global.is_invalid() {
        return;
    }
    let drop = HDROP(global.0);
    let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    let mut buffer = Vec::new();
    for index in 0..count {
        let len = unsafe { DragQueryFileW(drop, index, None) } as usize;
        if len == 0 {
            continue;
        }
        buffer.resize(len + 1, 0);
        let copied = unsafe { DragQueryFileW(drop, index, Some(&mut buffer)) } as usize;
        if copied == len {
            visit(OsString::from_wide(&buffer[..copied]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{
        Foundation::GlobalFree,
        System::Memory::{GLOBAL_ALLOC_FLAGS, GMEM_FIXED, GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        UI::Shell::DROPFILES,
    };

    fn round_trip(flags: GLOBAL_ALLOC_FLAGS) {
        let names = [r"C:\Dosyalar\çığ 🖼.png", r"D:\ikinci dosya.txt"];
        let data: Vec<u16> = names.join("\0").encode_utf16().chain([0, 0]).collect();
        let header = DROPFILES {
            pFiles: size_of::<DROPFILES>() as u32,
            fWide: true.into(),
            ..Default::default()
        };
        let mut actual = Vec::new();
        unsafe {
            let global = GlobalAlloc(flags, size_of::<DROPFILES>() + data.len() * 2).unwrap();
            let base = GlobalLock(global).cast::<DROPFILES>();
            assert!(!base.is_null());
            base.write(header);
            base.add(1)
                .cast::<u16>()
                .copy_from_nonoverlapping(data.as_ptr(), data.len());
            let _ = GlobalUnlock(global);
            with_file_names(global, |name| actual.push(name));
            let _ = GlobalFree(Some(global));
        }
        assert_eq!(actual, names.map(OsString::from));
    }

    #[test]
    fn fixed_drop_header_offset_is_not_a_handle() {
        round_trip(GMEM_FIXED);
    }

    #[test]
    fn movable_clipboard_handle_is_not_a_data_pointer() {
        round_trip(GMEM_MOVEABLE);
    }

    #[test]
    fn null_drop_is_ignored() {
        unsafe { with_file_names(HGLOBAL::default(), |_| panic!("unexpected path")) }
    }
}
