use ct_codecs::{Base64UrlSafeNoPadding, Encoder};
use laravel::config::Section;
use sad_web_push::VapidSignatureBuilder;

#[derive(Debug, Clone, Section)]
pub struct Pulse {
    #[env("PULSE_REQUIRE_EXEDEV_AUTH", default = false)]
    pub require_exedev_auth: bool,
    #[env("PULSE_ALLOWED_EMAILS", separator = ",")]
    pub allowed_emails: Vec<String>,
    #[env("PULSE_API_TOKEN")]
    pub api_token: Option<String>,
    #[env("PULSE_TRUST_PROXIES", default = false)]
    pub trust_proxies: bool,
    #[env("VAPID_PUBLIC_KEY")]
    pub vapid_public_key: Option<String>,
    #[env("VAPID_PRIVATE_KEY")]
    pub vapid_private_key: Option<String>,
    #[env("VAPID_SUBJECT", default = "mailto:pulse@localhost")]
    pub vapid_subject: String,
}

impl Pulse {
    pub fn normalized_allowed_emails(&self) -> Vec<String> {
        self.allowed_emails
            .iter()
            .map(|item| item.trim().to_ascii_lowercase())
            .filter(|item| !item.is_empty())
            .collect()
    }

    pub fn auth_enabled(&self) -> bool {
        self.require_exedev_auth || !self.normalized_allowed_emails().is_empty()
    }

    pub fn resolved_vapid_public_key(&self) -> Option<String> {
        if let Some(explicit) = self
            .vapid_public_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Some(explicit.to_owned());
        }

        let private = self
            .vapid_private_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())?;

        let builder = VapidSignatureBuilder::from_base64_no_sub(private).ok()?;
        let pub_bytes = builder.get_public_key();
        Base64UrlSafeNoPadding::encode_to_string(pub_bytes).ok()
    }
}
