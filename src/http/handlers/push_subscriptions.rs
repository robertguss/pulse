use laravel::container::Inject;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::agent::push::{PushNotifier, PushPayload};
use crate::models::PushSubscription;

#[laravel::input]
#[validate(anyone)]
pub struct StorePushSubscription {
    #[validate(max_length(120))]
    pub device_label: Option<String>,
    #[validate(required, max_length(512))]
    pub endpoint: String,
    #[validate(required, max_length(128))]
    pub p256dh: String,
    #[validate(required, max_length(128))]
    pub auth: String,
}

pub async fn store(Valid(input): Valid<StorePushSubscription>) -> laravel::Result<Redirect> {
    let endpoint = input.endpoint.trim().to_owned();
    let allow_http = !laravel::config().app.env.is_production();
    let valid_scheme = endpoint.starts_with("https://") || (allow_http && endpoint.starts_with("http://"));

    if !valid_scheme {
        invalid!(endpoint => "Push subscription endpoint must use https://.");
    }

    let device_label = input
        .device_label
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| "Browser Device".to_owned());

    if let Some(mut existing) = PushSubscription::query()
        .filter(PushSubscription::endpoint.eq(&endpoint))
        .first()
        .await?
    {
        update!(existing {
            device_label,
            p256dh: input.p256dh.trim().to_owned(),
            auth: input.auth.trim().to_owned(),
        })
        .await?;
    } else {
        create!(PushSubscription {
            device_label,
            endpoint,
            p256dh: input.p256dh.trim().to_owned(),
            auth: input.auth.trim().to_owned(),
        })
        .await?;
    }

    Ok(Redirect::to("/?tab=settings").with("status", "Push notifications enabled for this device."))
}

pub async fn test(notifier: Inject<PushNotifier>) -> laravel::Result<Redirect> {
    let summary = notifier
        .send_to_all(&PushPayload {
            title: "Pulse".to_owned(),
            body: "Push notifications are active on this device.".to_owned(),
            url: "/?tab=settings".to_owned(),
            tag: "pulse-test".to_owned(),
        })
        .await?;

    let status = if summary.sent > 0 {
        format!("Sent test push to {} device(s).", summary.sent)
    } else {
        "No push notifications were delivered. Check VAPID keys and subscribed devices.".to_owned()
    };

    Ok(Redirect::to("/?tab=settings").with("status", status))
}

pub async fn destroy(push_subscription: PushSubscription) -> laravel::Result<Redirect> {
    push_subscription.delete().await?;

    Ok(Redirect::to("/?tab=settings").with("status", "Push subscription removed."))
}
