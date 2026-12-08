use laravel::prelude::*;

use crate::http::handlers::{api_health, api_search};

pub fn routes(route: &mut Router) {
    route.get("/v1/health", api_health::show);
    route.get("/v1/search", api_search::index);

    route.fallback(async || laravel::abort(404));
}
