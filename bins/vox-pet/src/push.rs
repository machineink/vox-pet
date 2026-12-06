//! Delivering reminders to devices.
//!
//! Web Push (RFC 8030, encrypted per RFC 8291, signed with VAPID per RFC 8292)
//! goes straight to the browser's push service. APNs and FCM need their keys
//! and are written to the log until then.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use pet_api::{Device, Platform, PushMessage, WebPushSubscription};
use web_push_native::jwt_simple::algorithms::{ECDSAP256KeyPairLike, ES256KeyPair};
use web_push_native::p256::PublicKey;
use web_push_native::{Auth, WebPushBuilder};

use crate::reminders::{LogNotifier, Notifier, Reminder, SendError};

/// The server's VAPID identity.
pub struct Vapid {
    key: ES256KeyPair,
    /// Who push services contact about this sender (`mailto:` or `https:`).
    subject: String,
    /// The public key, base64url, for browsers' `applicationServerKey`.
    pub public_key: String,
}

impl Vapid {
    /// Reads a private key (32 bytes, base64url).
    pub fn new(private_b64: &str, subject: &str) -> Result<Self, String> {
        if !(subject.starts_with("mailto:") || subject.starts_with("https://")) {
            return Err("the VAPID subject is a mailto: or https: URL".into());
        }
        let raw = B64
            .decode(private_b64.trim().trim_end_matches('='))
            .map_err(|_| "the VAPID key is not base64url")?;
        let key = ES256KeyPair::from_bytes(&raw).map_err(|e| format!("the VAPID key: {e}"))?;
        let public_key = B64.encode(key.key_pair().public_key().to_bytes_uncompressed());
        Ok(Vapid {
            key,
            subject: subject.to_owned(),
            public_key,
        })
    }

    /// A new private key, base64url: `vox-pet --vapid-keygen`.
    pub fn generate() -> String {
        B64.encode(ES256KeyPair::generate().to_bytes())
    }
}

/// Sends reminders: web push when a VAPID key is set, the log for the rest.
pub struct PushNotifier {
    vapid: Option<Vapid>,
    client: reqwest::Client,
}

impl PushNotifier {
    /// A notifier; without `vapid`, web push devices are logged too.
    pub fn new(vapid: Option<Vapid>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("an HTTP client with fixed settings builds");
        PushNotifier { vapid, client }
    }

    async fn web_push(
        &self,
        vapid: &Vapid,
        token: &str,
        reminder: &Reminder,
    ) -> Result<(), SendError> {
        let req = web_push_request(vapid, token, reminder)?;
        let (parts, body) = req.into_parts();
        let mut out = self.client.post(parts.uri.to_string()).body(body);
        for (name, value) in &parts.headers {
            out = out.header(name.as_str(), value.as_bytes());
        }
        let res = out
            .header("urgency", "normal")
            .send()
            .await
            .map_err(|e| SendError::Failed(e.to_string()))?;
        match res.status().as_u16() {
            200..=299 => Ok(()),
            // The subscription expired or was withdrawn.
            404 | 410 => Err(SendError::Gone),
            s => Err(SendError::Failed(format!("push service answered {s}"))),
        }
    }
}

/// The encrypted, VAPID-signed push request for one reminder to one browser.
pub fn web_push_request(
    vapid: &Vapid,
    token: &str,
    reminder: &Reminder,
) -> Result<http::Request<Vec<u8>>, SendError> {
    // Checked on registration; checked again, as the endpoint is where we send.
    let sub = WebPushSubscription::parse(token).map_err(|_| SendError::Gone)?;
    let key = B64
        .decode(sub.keys.p256dh.trim_end_matches('='))
        .ok()
        .and_then(|b| PublicKey::from_sec1_bytes(&b).ok())
        .ok_or(SendError::Gone)?;
    let auth = B64
        .decode(sub.keys.auth.trim_end_matches('='))
        .ok()
        .and_then(|b| Auth::try_from(b.as_slice()).ok())
        .ok_or(SendError::Gone)?;
    let endpoint = sub.endpoint.parse().map_err(|_| SendError::Gone)?;
    let body = serde_json::to_vec(&PushMessage {
        title: reminder.title.clone(),
        pet_urn: reminder.pet_urn.clone(),
    })
    .map_err(|e| SendError::Failed(e.to_string()))?;
    WebPushBuilder::new(endpoint, key, auth)
        .with_valid_duration(std::time::Duration::from_secs(12 * 3600))
        .with_vapid(&vapid.key, &vapid.subject)
        .build(body)
        .map_err(|e| SendError::Failed(e.to_string()))
}

impl Notifier for PushNotifier {
    async fn send(&self, device: &Device, reminder: &Reminder) -> Result<(), SendError> {
        match (&device.platform, &self.vapid) {
            (Platform::WebPush, Some(vapid)) => self.web_push(vapid, &device.token, reminder).await,
            _ => LogNotifier.send(device, reminder).await,
        }
    }
}
