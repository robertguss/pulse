use std::time::Duration;

use ct_codecs::{Base64UrlSafeNoPadding, Encoder};
use http::StatusCode;
use p256::SecretKey;
use sad_web_push::{
    ContentEncoding, SubscriptionInfo, Urgency, VapidSignatureBuilder, WebPushError, WebPushMessageBuilder,
    request_builder,
};
use serde::Serialize;
use thiserror::Error;

use crate::config::pulse::Pulse;
use crate::models::PushSubscription;

#[derive(Debug, Error)]
pub enum PushError {
    #[error("failed to generate random key material: {0}")]
    Entropy(String),
    #[error("failed to encode VAPID key: {0}")]
    Encoding(String),
    #[error("web push error: {0}")]
    WebPush(#[from] WebPushError),
    #[error("http transport error: {0}")]
    Transport(#[from] reqwest::Error),
}

#[derive(Clone, Debug, Serialize)]
pub struct PushPayload {
    pub title: String,
    pub body: String,
    pub url: String,
    pub tag: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PushDeliverySummary {
    pub sent: usize,
    pub pruned: usize,
    pub skipped: usize,
}

#[derive(Clone)]
pub struct PushNotifier {
    client: reqwest::Client,
    allow_insecure_endpoints: bool,
}

impl Default for PushNotifier {
    fn default() -> Self {
        Self::new()
    }
}

impl PushNotifier {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
            .expect("reqwest client builds");

        Self {
            client,
            allow_insecure_endpoints: false,
        }
    }

    pub fn for_testing() -> Self {
        Self {
            allow_insecure_endpoints: true,
            ..Self::new()
        }
    }

    pub async fn send_to_all(&self, payload: &PushPayload) -> laravel::Result<PushDeliverySummary> {
        let subscriptions = PushSubscription::query()
            .order_by(PushSubscription::id.asc())
            .get()
            .await?;
        if subscriptions.is_empty() {
            return Ok(PushDeliverySummary::default());
        }

        let config = laravel::config();
        let pulse = config.section::<Pulse>();
        let Some(private_key) = pulse
            .vapid_private_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            return Ok(PushDeliverySummary {
                sent: 0,
                pruned: 0,
                skipped: subscriptions.len(),
            });
        };

        let subject = pulse.vapid_subject.trim();
        let body_bytes = serde_json::to_vec(payload)?;
        let mut summary = PushDeliverySummary::default();

        for sub in subscriptions {
            match self.send_single(&sub, private_key, subject, &body_bytes).await {
                Ok(()) => summary.sent += 1,
                Err(PushError::WebPush(WebPushError::EndpointNotValid(_) | WebPushError::EndpointNotFound(_))) => {
                    let _ = sub.delete().await;
                    summary.pruned += 1;
                }
                Err(error) => {
                    tracing::warn!(subscription_id = sub.id, %error, "Web Push delivery failed");
                    summary.skipped += 1;
                }
            }
        }

        Ok(summary)
    }

    async fn send_single(
        &self,
        sub: &PushSubscription,
        private_key: &str,
        subject: &str,
        body_bytes: &[u8],
    ) -> Result<(), PushError> {
        let info = SubscriptionInfo::new(sub.endpoint.as_str(), sub.p256dh.as_str(), sub.auth.as_str());

        let mut sig_builder = VapidSignatureBuilder::from_base64(private_key, &info)?;
        sig_builder.allow_insecure_endpoint(self.allow_insecure_endpoints);
        if !subject.is_empty() {
            sig_builder.add_claim("sub", subject);
        }
        let signature = sig_builder.build()?;

        let mut msg_builder = WebPushMessageBuilder::new(&info);
        msg_builder.allow_insecure_endpoint(self.allow_insecure_endpoints);
        msg_builder.set_ttl(3600);
        msg_builder.set_urgency(Urgency::High);
        msg_builder.set_payload(ContentEncoding::Aes128Gcm, body_bytes);
        msg_builder.set_vapid_signature(signature);

        let message = msg_builder.build()?;
        let built = request_builder::try_build_request::<Vec<u8>>(message)?;
        let (parts, payload) = built.into_parts();

        let mut req = self.client.post(parts.uri.to_string());
        for (name, value) in &parts.headers {
            if name.as_str().eq_ignore_ascii_case("content-length") {
                continue;
            }
            req = req.header(name, value);
        }

        let response = req.body(payload).send().await?;
        let status = StatusCode::from_u16(response.status().as_u16()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let resp_bytes = response.bytes().await?.to_vec();

        request_builder::parse_response(status, resp_bytes)?;
        Ok(())
    }
}

pub fn generate_vapid_keypair() -> Result<(String, String), PushError> {
    let mut secret_bytes = [0u8; 32];
    loop {
        getrandom::fill(&mut secret_bytes).map_err(|err| PushError::Entropy(err.to_string()))?;
        if SecretKey::from_slice(&secret_bytes).is_ok() {
            break;
        }
    }

    let private_b64 =
        Base64UrlSafeNoPadding::encode_to_string(secret_bytes).map_err(|err| PushError::Encoding(err.to_string()))?;
    let partial = VapidSignatureBuilder::from_base64_no_sub(&private_b64)?;
    let public_b64 = Base64UrlSafeNoPadding::encode_to_string(partial.get_public_key())
        .map_err(|err| PushError::Encoding(err.to_string()))?;

    Ok((public_b64, private_b64))
}
