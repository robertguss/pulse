use laravel::prelude::*;

use crate::http::handlers::{api_health, api_search, mcp_discoveries};

pub fn routes(route: &mut Router) {
    route.get("/v1/health", api_health::show);
    route.get("/v1/search", api_search::index);
    route.post("/v1/mcp-instances/{mcp_instance}/discover", mcp_discoveries::store);

    route.fallback(async || laravel::abort(404));
}
