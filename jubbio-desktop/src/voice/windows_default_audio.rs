/// Resolve the Windows console endpoint rather than the communications endpoint.
pub fn system_default(input: bool) -> Result<String, String> {
    use windows::Win32::{Media::Audio::*, System::Com::*};

    struct ComGuard;
    impl Drop for ComGuard {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    unsafe {
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED);
        // An existing STA can also enumerate devices. Balance only a successful initialization.
        let _guard = initialized.is_ok().then(|| ComGuard);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let endpoint = enumerator
            .GetDefaultAudioEndpoint(if input { eCapture } else { eRender }, eConsole)
            .map_err(|e| e.to_string())?;
        let id = endpoint.GetId().map_err(|e| e.to_string())?;
        let result = id.to_string().map_err(|e| e.to_string());
        CoTaskMemFree(Some(id.0.cast()));
        result
    }
}
