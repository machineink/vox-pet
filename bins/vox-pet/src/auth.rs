//! Who is calling.
//!
//! Production callers present a vox.directory OAuth 2.1 access token with
//! audience `https://api.vox.pet`. vox.directory's authorization server is not
//! built yet (its plan, phase 2), so [`Auth::Directory`] refuses every request
//! until token verification lands. [`Auth::Dev`] trusts an `X-Dev-User`
//! header and is only allowed on a loopback address (see `main.rs`).

use axum::extract::FromRequestParts;
use axum::http::request::Parts;

use crate::api::ApiError;

/// Header naming the caller in development mode.
pub const DEV_USER_HEADER: &str = "x-dev-user";

/// How callers are identified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Auth {
    /// vox.directory access tokens. Not available yet: every call is refused.
    Directory,
    /// Development only: the `X-Dev-User` header names the caller's user URN.
    Dev,
}

/// The calling person's vox.directory user URN (`urn:vox:user:<id>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner(pub String);

/// Whether `urn` looks like a vox.directory user URN.
pub fn is_user_urn(urn: &str) -> bool {
    urn.strip_prefix("urn:vox:user:").is_some_and(|id| {
        !id.is_empty()
            && id.len() <= 64
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

impl FromRequestParts<std::sync::Arc<crate::State>> for Owner {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &std::sync::Arc<crate::State>,
    ) -> Result<Self, Self::Rejection> {
        match state.auth {
            Auth::Directory => Err(ApiError::unauthorized(
                "sign-in through vox.directory is not available yet",
            )),
            Auth::Dev => {
                let urn = parts
                    .headers
                    .get(DEV_USER_HEADER)
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| ApiError::unauthorized("missing X-Dev-User header"))?;
                if !is_user_urn(urn) {
                    return Err(ApiError::unauthorized(
                        "X-Dev-User must be urn:vox:user:<id>",
                    ));
                }
                Ok(Owner(urn.to_owned()))
            }
        }
    }
}
