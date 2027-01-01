/// Exemption may only use a fresh local administrator decision for an
/// unrestricted room. This never grants channel or voice permissions.
pub(super) fn exempt(
    fresh: bool,
    administrator: bool,
    restricted: bool,
    permitted: bool,
    lock: Option<(bool, Option<u64>)>,
) -> bool {
    fresh && administrator && !restricted && permitted && matches!(lock, None | Some((true, None)))
}

#[cfg(test)]
mod tests {
    use super::exempt;

    #[test]
    fn admin_exemption_never_confers_voice_age_or_temporary_admission() {
        for lock in [None, Some((true, None))] {
            assert!(exempt(true, true, false, true, lock));
            assert!(!exempt(false, true, false, true, lock));
            assert!(!exempt(true, false, false, true, lock));
            assert!(!exempt(true, true, true, true, lock));
            assert!(!exempt(true, true, false, false, lock));
        }
        for lock in [(false, None), (true, Some(0)), (true, Some(10_000)), (false, Some(9))] {
            assert!(!exempt(true, true, false, true, Some(lock)));
        }
    }
}
