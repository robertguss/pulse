use laravel::prelude::*;

use crate::http::handlers::api_health;

pub fn routes(route: &mut Router) {
    route.get("/v1/health", api_health::show);

    route.fallback(async || laravel::abort(404));
}
