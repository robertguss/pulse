use app::agent::memory::{MemoryStore, build_system_prompt};
use app::models::{Bot, ProviderKey};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn memory_store_validates_slugs_and_roundtrips_markdown(app: Application) -> laravel::Result<()> {
    let temp = std::env::temp_dir().join(format!(
        "pulse-mem-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let store = MemoryStore::new(&temp);
    app.swap(store.clone());

    assert!(MemoryStore::validate_slug("work").is_ok());
    assert!(MemoryStore::validate_slug("personal-ops_2").is_ok());
    assert!(MemoryStore::validate_slug("../etc").is_err());
    assert!(MemoryStore::validate_slug("Work").is_err());
    assert!(MemoryStore::validate_slug("").is_err());

    let bot = create!(Bot::factory() {
        slug: "finance",
        name: "Finance",
    })
    .await?;

    app.put("/memory/user")
        .form([("content", "# Owner\n- Timezone: America/New_York")])
        .await
        .assert_redirect_to("/?tab=memory");

    app.put(format!("/bots/{}/memory", bot.id))
        .form([
            ("soul_md", "# Finance\nStrictly read-only analysis."),
            ("memory_md", "# Memory\nChecking account is Mercury."),
        ])
        .await
        .assert_redirect_to("/?bot=finance&tab=memory");

    let user_md = store.read_user_md().await?;
    let bot_mem = store.read_bot_memory("finance", "Finance", None).await?;

    assert!(user_md.contains("America/New_York"));
    assert!(bot_mem.soul_md.contains("Strictly read-only"));
    assert!(bot_mem.memory_md.contains("Mercury"));
    assert!(store.bot_workspace_dir("finance")?.exists());

    let system = build_system_prompt("Finance", &user_md, &bot_mem.soul_md, &bot_mem.memory_md);
    let soul_pos = system.find("Strictly read-only").expect("soul present");
    let user_pos = system.find("America/New_York").expect("user present");
    let mem_pos = system.find("Mercury").expect("memory present");
    assert!(soul_pos < user_pos && user_pos < mem_pos);

    let _ = std::fs::remove_dir_all(&temp);

    Ok(())
}

#[laravel::test]
async fn provider_keys_are_encrypted_at_rest_and_never_serialized(app: Application) -> laravel::Result<()> {
    let secret = "sk-or-v1-super-secret-token-987654";

    app.post("/providers")
        .form([
            ("provider", "openrouter"),
            ("label", "Main OpenRouter"),
            ("api_key", secret),
        ])
        .await
        .assert_redirect_to("/?tab=settings");

    let key = ProviderKey::query().first().await?.expect("provider key saved");
    assert_eq!(key.api_key.as_str(), secret);

    let raw_stored: String = db::query!("SELECT api_key FROM provider_keys WHERE id = {key.id}")
        .scalar()
        .await?
        .expect("raw column exists");
    assert_ne!(raw_stored, secret);
    assert!(!raw_stored.contains(secret));

    let serialized = serde_json::to_string(&key)?;
    assert!(!serialized.contains(secret));
    assert!(!serialized.contains("api_key"));

    app.post("/providers")
        .form([
            ("provider", "custom"),
            ("label", "Missing Base URL"),
            ("api_key", "local-key"),
        ])
        .await
        .assert_redirect()
        .assert_invalid(&["base_url"]);

    app.delete(format!("/providers/{}", key.id))
        .await
        .assert_redirect_to("/?tab=settings");

    app.assert_database_count("provider_keys", 0).await;

    Ok(())
}
