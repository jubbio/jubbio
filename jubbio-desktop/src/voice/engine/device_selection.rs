/// Browser device IDs and native endpoint IDs are different namespaces. Shared
/// account settings can therefore contain an ID this native client cannot use.
pub(super) fn available_or_default<'a, 'b>(saved: &'a str, available: impl IntoIterator<Item = &'b str>) -> &'a str {
    if saved == "default" || available.into_iter().any(|id| id == saved) {
        saved
    } else {
        "default"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_available_native_endpoints_and_system_default() {
        assert_eq!(available_or_default("native-mic", ["native-mic", "native-usb"]), "native-mic");
        assert_eq!(available_or_default("default", ["native-mic"]), "default");
    }

    #[test]
    fn browser_ids_and_unplugged_devices_fall_back_to_default() {
        for id in ["browser-hashed-device-id", "unplugged-usb", "communications", ""] {
            assert_eq!(available_or_default(id, ["native-mic"]), "default");
        }
    }
}
