//! Central direct-upload protocol. Request/response DTOs are checked against
//! message-service/internal/handlers/direct_upload.go (Init, respond, Complete).
use crate::app_api::react::{Request, RequestBody, Target};
use crate::app_api::{ApiError, AppApi};
use crate::rest::{to_json, Upload};
use serde::{Deserialize, Serialize};
use serde_json::json;
mod coordinator;
pub use coordinator::{PreparedUploads, UploadCoordinator, UploadFile};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UploadKind {
    Message,
    Forum,
}
pub type SupportedKind = UploadKind;
pub type PrepareDirectUploadsKind = UploadKind;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadCapabilities {
    pub enabled: bool,
    #[serde(default)]
    pub proxy: bool,
    pub forum: bool,
    pub part_size: i64,
    pub max_size: i64,
    pub legacy_max_size: i64,
}

/// `DirectUploadHandler.Init`: one file per upload session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadInitRequest {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub proxy: bool,
    pub filename: String,
    pub content_type: String,
    pub size: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<i64>,
    pub is_spoiler: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Part {
    pub number: i64,
    pub url: String,
    pub offset: i64,
    pub size: i64,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadSession {
    pub id: String,
    #[serde(default)]
    pub proxy: bool,
    pub status: String,
    pub parts: Vec<Part>,
    pub expires_at: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadCompleted {
    pub id: String,
    pub status: String,
    pub url: Option<String>,
}

/// The ids/nonce supplied to the message and forum APIs after completion.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Batch {
    pub ids: Vec<String>,
    pub nonce: String,
}

fn target(base: Option<&str>) -> Target<'_> {
    base.map(Target::Instance).unwrap_or(Target::Gateway)
}

pub fn get_upload_capabilities(api: &AppApi, instance_base: Option<&str>) -> Result<UploadCapabilities, ApiError> {
    api.execute_args_body("directUploads.supported#1", &json!({}), target(instance_base), None)?
        .json()
}

pub fn supported(api: &AppApi, instance_base: Option<&str>, kind: &UploadKind) -> Result<bool, ApiError> {
    match get_upload_capabilities(api, instance_base) {
        Ok(capabilities) => {
            Ok((capabilities.enabled || capabilities.proxy)
                && (!matches!(kind, UploadKind::Forum) || capabilities.forum))
        }
        Err(error) if matches!(error.status, Some(404 | 405 | 501)) => Ok(false),
        Err(error) => Err(error),
    }
}

/// `PUT` to a presigned part URL. The transport rejects non-Bunny URLs and strips credentials.
pub fn put_part(api: &AppApi, part: &Part, file: &Upload) -> Result<(), ApiError> {
    put_part_stream(
        api,
        None,
        part,
        std::sync::Arc::new(file.clone()),
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        std::sync::Arc::new(|_| {}),
    )
}

fn put_part_stream(
    api: &AppApi,
    proxy_id: Option<&str>,
    part: &Part,
    file: std::sync::Arc<Upload>,
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    progress: std::sync::Arc<dyn Fn(u64) + Send + Sync>,
) -> Result<(), ApiError> {
    let start = usize::try_from(part.offset).map_err(|_| ApiError::local("invalid upload offset"))?;
    let size = usize::try_from(part.size).map_err(|_| ApiError::local("invalid upload size"))?;
    let end = start
        .checked_add(size)
        .ok_or_else(|| ApiError::local("upload range overflow"))?;
    if end > file.bytes.len() {
        return Err(ApiError::local("upload range exceeds file size"));
    }
    struct Reader {
        file: std::sync::Arc<Upload>,
        start: usize,
        offset: usize,
        end: usize,
        cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
        progress: std::sync::Arc<dyn Fn(u64) + Send + Sync>,
    }
    impl std::io::Read for Reader {
        fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
            if self.cancelled.load(std::sync::atomic::Ordering::Acquire) {
                return Err(std::io::Error::other("upload cancelled"));
            }
            let count = output.len().min(64 * 1024).min(self.end - self.offset);
            output[..count].copy_from_slice(&self.file.bytes[self.offset..self.offset + count]);
            self.offset += count;
            (self.progress)((self.offset - self.start) as u64);
            Ok(count)
        }
    }
    if let Some(id) = proxy_id {
        if id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit()) || part.number <= 0 || size > 8 * 1024 * 1024 {
            return Err(ApiError::local("invalid proxy part"));
        }
    }
    let reader = Reader {
        file,
        start,
        offset: start,
        end,
        cancelled,
        progress,
    };
    let number = part.number.to_string();
    let proxy_bindings = [("id", proxy_id.unwrap_or_default()), ("part.number", number.as_str())];
    let signed_bindings = [("part.url", part.url.as_str())];
    let body = Some(RequestBody::Raw {
        content_type: reqwest::header::HeaderValue::from_static("application/octet-stream"),
        body: reqwest::blocking::Body::sized(reader, size as u64),
    });
    let response = if proxy_id.is_some() {
        api.execute_react(
            "directUploads.putProxyPart#1",
            Request {
                target: Target::Gateway,
                bindings: &proxy_bindings,
                timeout: Some(std::time::Duration::from_secs(120)),
                body,
                ..Default::default()
            },
        )?
    } else {
        api.execute_react(
            "directUploads.putPart#1",
            Request {
                target: Target::External,
                bindings: &signed_bindings,
                timeout: Some(std::time::Duration::from_secs(600)),
                body,
                ..Default::default()
            },
        )?
    };
    response.bytes().map(|_| ())
}

pub fn get_upload_session(
    api: &AppApi,
    instance_base: Option<&str>,
    session_id: &str,
) -> Result<UploadSession, ApiError> {
    api.execute_args_body(
        "directUploads.prepareDirectUploads#1",
        &json!({"session": {"id": session_id}}),
        target(instance_base),
        None,
    )?
    .json()
}

pub fn create_upload_session(
    api: &AppApi,
    instance_base: Option<&str>,
    channel_id: &str,
    request: &UploadInitRequest,
) -> Result<UploadSession, ApiError> {
    // Use the typed DTO directly; the web function's local `metadata` and `index`
    // are implementation details, not optional API parameters.
    api.execute_react(
        "directUploads.prepareDirectUploads#2",
        Request {
            target: target(instance_base),
            bindings: &[("channelId", channel_id)],
            body: Some(RequestBody::Json(to_json(request))),
            ..Default::default()
        },
    )?
    .json()
}

pub fn complete_upload_session(
    api: &AppApi,
    instance_base: Option<&str>,
    session_id: &str,
) -> Result<UploadCompleted, ApiError> {
    api.execute_args_body(
        "directUploads.prepareDirectUploads#3",
        &json!({"session": {"id": session_id}}),
        target(instance_base),
        None,
    )?
    .json()
}

/// Reissue part URLs after an expired signature; same backend DTO as session status.
pub fn refresh_upload_session(
    api: &AppApi,
    instance_base: Option<&str>,
    session_id: &str,
) -> Result<UploadSession, ApiError> {
    api.execute_args_body(
        "directUploads.prepareDirectUploads.worker#1",
        &json!({"session": {"id": session_id}}),
        target(instance_base),
        None,
    )?
    .json()
}

pub fn cancel_direct_upload(api: &AppApi, instance_base: Option<&str>, session_id: &str) -> Result<(), ApiError> {
    api.execute_args_body(
        "directUploads.cancelDirectUpload#1",
        &json!({"session": {"id": session_id}}),
        target(instance_base),
        None,
    )?
    .bytes()
    .map(|_| ())
}
