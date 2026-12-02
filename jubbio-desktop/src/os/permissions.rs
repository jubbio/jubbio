//! Permission routing for embedded web views.

pub fn webview(kind: wry::PermissionKind) -> wry::PermissionResponse {
    use wry::PermissionKind;
    match kind {
        PermissionKind::Microphone | PermissionKind::Camera | PermissionKind::Notifications => {
            wry::PermissionResponse::Allow
        }
        _ => wry::PermissionResponse::Default,
    }
}
