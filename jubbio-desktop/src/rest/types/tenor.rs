use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorFeaturedResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub results: Vec<TenorGif>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGif {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub media_formats: TenorGifMediaFormats,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub created: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub content_description: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub itemurl: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub flags: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub hasaudio: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub content_description_source: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormats {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub gif: TenorGifMediaFormatsGif,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub tinygif: TenorGifMediaFormatsTinygif,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub nanogif: TenorGifMediaFormatsNanogif,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tinygifpreview: Option<TenorGifMediaFormatsTinygifpreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nanogifpreview: Option<TenorGifMediaFormatsNanogifpreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webp: Option<TenorGifMediaFormatsWebp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webm: Option<TenorGifMediaFormatsWebm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tinywebm: Option<TenorGifMediaFormatsTinywebm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nanowebm: Option<TenorGifMediaFormatsNanowebm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mp4: Option<TenorGifMediaFormatsMp4>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loopedmp4: Option<TenorGifMediaFormatsLoopedmp4>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tinymp4: Option<TenorGifMediaFormatsTinymp4>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mediumgif: Option<TenorGifMediaFormatsMediumgif>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gifpreview: Option<TenorGifMediaFormatsGifpreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<TenorGifMediaFormatsPreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nanomp4: Option<TenorGifMediaFormatsNanomp4>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsGif {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_number"
    )]
    pub duration: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsTinygif {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_number"
    )]
    pub duration: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsNanogif {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_number"
    )]
    pub duration: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsTinygifpreview {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsNanogifpreview {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsWebp {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsWebm {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsTinywebm {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsNanowebm {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsMp4 {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsLoopedmp4 {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsTinymp4 {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsMediumgif {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsGifpreview {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsPreview {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorGifMediaFormatsNanomp4 {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub url: String,
    #[serde(deserialize_with = "crate::rest::lenient::number")]
    pub duration: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub preview: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub dims: Vec<i64>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub size: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorSearchResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub results: Vec<TenorGif>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorAutocompleteResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub results: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorSearchSuggestionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub results: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorCategoriesResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub tags: Vec<TenorCategory>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub locale: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorCategory {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub searchterm: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub path: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub image: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TenorTrendingTermsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub results: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub locale: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tenor sends `duration` in fractional seconds; an i64-only decode used to fail the whole
    /// featured/search response, leaving the GIF picker with "categories failed to load".
    #[test]
    fn featured_decodes_fractional_durations() {
        let payload = serde_json::json!({
            "results": [{
                "id": "1",
                "title": "hello",
                "media_formats": {
                    "gif": {"url": "u", "dims": [498, 498], "size": 10, "duration": 3.6},
                    "tinygif": {"url": "u", "dims": [220, 220], "size": 10, "duration": null}
                },
                "created": 1728021715,
                "hasaudio": true
            }],
            "next": "2",
            "locale": "tr"
        });
        let featured: TenorFeaturedResponse = serde_json::from_value(payload).unwrap();
        assert_eq!(featured.results[0].media_formats.gif.duration, Some(3));
        assert_eq!(featured.results[0].media_formats.tinygif.duration, None);
    }
}
