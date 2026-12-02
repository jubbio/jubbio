//! Quiet Windows Notification Center entries. GPUI owns the visible popup and the sound.
use std::{
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    sync::{mpsc, OnceLock},
};
use windows::{
    core::{w, Interface, Result, GUID, HSTRING, PCWSTR, PROPVARIANT},
    Data::Xml::Dom::XmlDocument,
    Win32::{
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_AppUserModel_ToastActivatorCLSID},
        System::{
            Com::StructuredStorage::InitPropVariantFromCLSID,
            Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
                COINIT_APARTMENTTHREADED, STGM_READWRITE,
            },
            WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
        },
        UI::Shell::{
            IShellLinkW,
            PropertiesSystem::{IPropertyStore, PSCoerceToCanonicalValue},
            SetCurrentProcessExplicitAppUserModelID, ShellLink,
        },
    },
    UI::Notifications::{ToastNotification, ToastNotificationManager, ToastNotifier},
};

const APP_ID: &str = "com.jubbio.desktop";
// Protocol activation uses a placeholder CLSID on the Start menu link for Action Center retention.
const ACTIVATOR: GUID = GUID::from_u128(0xa126a709_0fa4_4b0f_8430_1f10a5ae0be2);

pub fn register_process_identity() {
    if let Err(error) = unsafe { SetCurrentProcessExplicitAppUserModelID(w!("com.jubbio.desktop")) } {
        eprintln!("notification identity: {error}");
    }
}

/// Invoked by the installer for its own Start menu shortcut, including in-place updates.
pub fn register_shortcut(path: &OsStr) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let result = (|| {
        let path: Vec<u16> = path.encode_wide().chain(Some(0)).collect();
        let path = PCWSTR(path.as_ptr());
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;
            file.Load(path, STGM_READWRITE)?;
            let properties: IPropertyStore = link.cast()?;
            let mut id = PROPVARIANT::from(APP_ID);
            PSCoerceToCanonicalValue(&PKEY_AppUserModel_ID, &mut id)?;
            properties.SetValue(&PKEY_AppUserModel_ID, &id)?;
            let activator = InitPropVariantFromCLSID(&ACTIVATOR)?;
            properties.SetValue(&PKEY_AppUserModel_ToastActivatorCLSID, &activator)?;
            properties.Commit()?;
            file.Save(path, true)
        }
    })();
    unsafe { CoUninitialize() };
    result
}

struct Notification {
    account: i64,
    tag: String,
    title: String,
    body: String,
    launch: String,
}

pub(super) fn enqueue(account: i64, tag: String, title: &str, body: &str, launch: String) {
    static WORKER: OnceLock<Option<mpsc::SyncSender<Notification>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (sender, receiver) = mpsc::sync_channel(64);
        std::thread::Builder::new()
            .name("jubbio-notification-history".into())
            .spawn(move || write_history(receiver))
            .ok()
            .map(|_| sender)
    });
    if let Some(worker) = worker {
        let _ = worker.try_send(Notification {
            account,
            tag,
            title: title.into(),
            body: body.into(),
            launch,
        });
    }
}

fn write_history(receiver: mpsc::Receiver<Notification>) {
    if let Err(error) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        eprintln!("notification center: {error}");
        return;
    }
    let result = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID));
    match result {
        Ok(notifier) => {
            let mut reported_error = false;
            for entry in receiver {
                match entry.show(&notifier) {
                    Ok(()) => reported_error = false,
                    Err(error) if !reported_error => {
                        eprintln!("notification center: {error}");
                        reported_error = true;
                    }
                    Err(_) => {}
                }
            }
        }
        Err(error) => eprintln!("notification center: {error}"),
    }
    unsafe { RoUninitialize() };
}

impl Notification {
    fn xml(&self) -> String {
        format!(
            "<toast activationType=\"protocol\" launch=\"{}\"><visual><binding template=\"ToastGeneric\">+             <text>{}</text><text>{}</text></binding></visual><audio silent=\"true\"/></toast>",
            xml_text(&self.launch), xml_text(&self.title), xml_text(&self.body),
        )
    }

    fn show(&self, notifier: &ToastNotifier) -> Result<()> {
        let toast = self.quiet_toast()?;
        notifier.Show(&toast)
    }

    fn quiet_toast(&self) -> Result<ToastNotification> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(self.xml()))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        toast.SetGroup(&HSTRING::from(self.account.to_string()))?;
        toast.SetTag(&HSTRING::from(self.tag.as_str()))?;
        toast.SetSuppressPopup(true)?;
        Ok(toast)
    }
}

fn xml_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_notification_shortcut_persists_identity_and_history_opt_in() {
        use windows::Win32::System::Com::StructuredStorage::{PropVariantToGUID, PropVariantToString};

        let path = std::env::temp_dir().join(format!("jubbio-notification-{}.lnk", std::process::id()));
        let wide_path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let exe: Vec<u16> = std::env::current_exe()
            .unwrap()
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.SetPath(PCWSTR(exe.as_ptr())).unwrap();
                let file: IPersistFile = link.cast().unwrap();
                file.Save(PCWSTR(wide_path.as_ptr()), true).unwrap();
            }
            register_shortcut(path.as_os_str()).unwrap();
            let (id, activator) = {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                let file: IPersistFile = link.cast().unwrap();
                file.Load(PCWSTR(wide_path.as_ptr()), STGM_READWRITE).unwrap();
                let properties: IPropertyStore = link.cast().unwrap();
                let app_id = properties.GetValue(&PKEY_AppUserModel_ID).unwrap();
                let activator = properties.GetValue(&PKEY_AppUserModel_ToastActivatorCLSID).unwrap();
                let mut id = [0u16; 128];
                PropVariantToString(&app_id, &mut id).unwrap();
                let end = id.iter().position(|code| *code == 0).unwrap();
                (
                    String::from_utf16(&id[..end]).unwrap(),
                    PropVariantToGUID(&activator).unwrap(),
                )
            };
            CoUninitialize();
            std::fs::remove_file(path).unwrap();
            assert_eq!(id, APP_ID);
            assert_eq!(activator, ACTIVATOR);
        }
    }

    #[test]
    fn notification_center_toast_is_suppressed_and_has_a_stable_tag() {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
        let entry = Notification {
            title: "Ada & friends".into(),
            body: "<hello> \u{1} 👋".into(),
            launch: "jubbio://notification/42/0/66/123".into(),
            account: 42,
            tag: "message-123".into(),
        };
        let xml = entry.xml();
        assert!(xml.contains("Ada &amp; friends") && xml.contains("&lt;hello&gt;"));
        assert!(xml.contains("<audio silent=\"true\"/>"));
        let toast = entry.quiet_toast().unwrap();
        assert!(toast.SuppressPopup().unwrap());
        assert_eq!(toast.Tag().unwrap().to_string(), "message-123");
        drop(toast);
        unsafe { RoUninitialize() };
    }
}
