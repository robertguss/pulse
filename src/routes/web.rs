use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{approval_decisions, approvals, bots, dashboard};

pub fn routes(route: &mut Router) {
    route.get("/", dashboard::index);
    route.post("/bots", bots::store);
    route.post("/approvals", approvals::store);
    route.post("/approvals/{approval}/decision", approval_decisions::store);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
