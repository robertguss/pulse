use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{
    approval_decisions, approvals, bot_builtins, bot_mcp_grants, bot_memory, bots, dashboard, guardrails,
    mcp_instances, mcp_oauth, messages, provider_keys, push_subscriptions, routine_runs, routines, thread_compactions,
    threads, tool_policies, user_memory,
};

pub fn routes(route: &mut Router) {
    route.get("/", dashboard::index);
    route.post("/bots", bots::store);
    route.patch("/bots/{bot}", bots::update);
    route.put("/bots/{bot}/memory", bot_memory::update);
    route.put("/bots/{bot}/builtins", bot_builtins::update);
    route.post("/bots/{bot}/mcp-grants", bot_mcp_grants::store);
    route.delete("/mcp-grants/{grant}", bot_mcp_grants::destroy);
    route.post("/bots/{bot}/tool-policies", tool_policies::store);
    route.delete("/tool-policies/{policy}", tool_policies::destroy);
    route.post("/mcp-instances", mcp_instances::store);
    route.get("/mcp-instances/oauth/callback", mcp_oauth::callback);
    route.get("/mcp-instances/{mcp_instance}/oauth/start", mcp_oauth::start);
    route.patch("/mcp-instances/{mcp_instance}", mcp_instances::update);
    route.delete("/mcp-instances/{mcp_instance}", mcp_instances::destroy);
    route.post("/bots/{bot}/routines", routines::store);
    route.patch("/routines/{routine}", routines::update);
    route.delete("/routines/{routine}", routines::destroy);
    route.post("/routines/{routine}/runs", routine_runs::store);
    route.post("/bots/{bot}/threads", threads::store);
    route.patch("/threads/{thread}", threads::update);
    route.delete("/threads/{thread}", threads::destroy);
    route.post("/threads/{thread}/compact", thread_compactions::store);
    route.post("/threads/{thread}/messages", messages::store);
    route.put("/memory/user", user_memory::update);
    route.patch("/settings/guardrails", guardrails::update);
    route.post("/settings/kill-switch", guardrails::toggle_kill_switch);
    route.post("/providers", provider_keys::store);
    route.delete("/providers/{provider_key}", provider_keys::destroy);
    route.post("/push-subscriptions", push_subscriptions::store);
    route.post("/push-subscriptions/test", push_subscriptions::test);
    route.delete("/push-subscriptions/{push_subscription}", push_subscriptions::destroy);
    route.post("/approvals", approvals::store);
    route.post("/approvals/{approval}/decision", approval_decisions::store);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
