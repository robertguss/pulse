use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::agent::llm::LlmRouter;
use crate::agent::mcp::McpManager;
use crate::agent::memory::MemoryStore;
use crate::agent::push::PushNotifier;
use crate::config::pulse::Pulse;
use crate::http::middleware::{HandleInertiaRequests, verify_exedev_access};
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|services| {
            services.singleton(async |_app| Ok(LlmRouter::new()));
            services.singleton(async |_app| Ok(MemoryStore::new(MemoryStore::default_root())));
            services.singleton(async |_app| Ok(McpManager::new()));
            services.singleton(async |_app| Ok(PushNotifier::new()));
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            if config.section::<Pulse>().trust_proxies {
                middleware.trust_proxies(["*"]);
            }

            middleware.web(|web| {
                web.prepend(verify_exedev_access);
                web.append(inertia::middleware(HandleInertiaRequests));
            });

            middleware.api(|api| {
                api.prepend(verify_exedev_access);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
