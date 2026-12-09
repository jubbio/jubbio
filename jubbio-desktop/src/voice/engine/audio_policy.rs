pub(super) fn bitrate(channel: Option<u64>, metadata: Option<u64>) -> u64 {
    channel.filter(|value| *value > 0)
        .or_else(|| metadata.filter(|value| *value > 0)).unwrap_or(64_000)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn channel_overrides_metadata_and_invalid_values_fall_back() {
        assert_eq!(bitrate(Some(128_000), Some(96_000)), 128_000);
        assert_eq!(bitrate(None, Some(96_000)), 96_000);
        assert_eq!(bitrate(Some(0), Some(0)), 64_000);
    }
}
