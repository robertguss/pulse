use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::config::pulse::Pulse;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let config = laravel::config();
        let pulse = config.section::<Pulse>();

        Ok(props! {
            name => config.app.name.clone(),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            ownerEmail => request.header("x-exedev-email").map(str::to_owned),
            vapidPublicKey => pulse.resolved_vapid_public_key(),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
