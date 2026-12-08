use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{
    approval_decisions, approvals, bot_memory, bots, dashboard, messages, provider_keys, threads, user_memory,
};

pub fn routes(route: &mut Router) {
    route.get("/", dashboard::index);
    route.post("/bots", bots::store);
    route.put("/bots/{bot}/memory", bot_memory::update);
    route.post("/bots/{bot}/threads", threads::store);
    route.patch("/threads/{thread}", threads::update);
    route.delete("/threads/{thread}", threads::destroy);
    route.post("/threads/{thread}/messages", messages::store);
    route.put("/memory/user", user_memory::update);
    route.post("/providers", provider_keys::store);
    route.delete("/providers/{provider_key}", provider_keys::destroy);
    route.post("/approvals", approvals::store);
    route.post("/approvals/{approval}/decision", approval_decisions::store);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
