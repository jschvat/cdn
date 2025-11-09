use serde::Deserialize;

#[derive(Deserialize)]
pub struct SubscribeRequest {
    pub url: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct UploadQuery {
    pub(crate) variants: Option<String>,
}

#[derive(Deserialize)]
pub struct RegisterRequest {
    pub(crate) email: String,
    pub(crate) password: String,
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub(crate) email: String,
    pub(crate) password: String,
}

#[derive(Deserialize)]
pub struct RefreshRequest {
    pub(crate) refresh_token: String,
}

#[derive(Deserialize)]
pub struct FileListQuery {
    pub(crate) mine: Option<bool>,
}

#[derive(Deserialize)]
pub struct CreateShortLinkRequest {
    pub(crate) variant_label: Option<String>,
    pub(crate) variant_id: Option<i32>,
    pub(crate) expires_in_seconds: Option<u64>,
}

#[derive(Deserialize)]
pub struct UpdateFileRequest {
    pub(crate) filename: Option<String>,
    pub(crate) visibility: Option<i16>,
}

#[derive(Deserialize)]
pub struct ResolveQuery {
    pub(crate) format: Option<String>,
    pub(crate) size: Option<String>,
}
