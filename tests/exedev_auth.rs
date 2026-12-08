use laravel::testing::prelude::*;

fn exedev_protected_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("PULSE_REQUIRE_EXEDEV_AUTH", "true"),
            ("PULSE_ALLOWED_EMAILS", "robert@example.com"),
            ("PULSE_API_TOKEN", "pulse-secret-vm-token"),
        ])
        .create()
}

#[laravel::test(app = exedev_protected_app)]
async fn exedev_auth_enforces_headers_redirects_and_api_tokens(app: Application) -> laravel::Result<()> {
    let html_unauth = app.get("/").header("accept", "text/html").await;
    html_unauth.assert_status(307);
    assert_eq!(html_unauth.header("location"), Some("/__exe.dev/login?redirect=/"));

    app.get("/api/v1/health")
        .header("accept", "application/json")
        .await
        .assert_unauthorized()
        .assert_json(json!({ "error": "unauthorized" }));

    app.get("/")
        .header("accept", "text/html")
        .header("x-exedev-userid", "usr_bad")
        .header("x-exedev-email", "intruder@example.com")
        .await
        .assert_forbidden();

    app.get("/api/v1/health")
        .header("accept", "application/json")
        .header("x-exedev-userid", "usr_bad")
        .header("x-exedev-email", "intruder@example.com")
        .await
        .assert_forbidden();

    app.get("/")
        .header("accept", "text/html")
        .header("x-exedev-userid", "usr_owner")
        .header("x-exedev-email", "ROBERT@example.com")
        .await
        .assert_ok();

    app.get("/api/v1/health")
        .header("x-exedev-userid", "usr_owner")
        .header("x-exedev-email", "robert@example.com")
        .await
        .assert_ok();

    app.get("/api/v1/health")
        .header("authorization", "Bearer pulse-secret-vm-token")
        .await
        .assert_ok();

    app.get("/api/v1/health")
        .header("authorization", "Bearer wrong-token")
        .await
        .assert_unauthorized();

    app.get("/up").await.assert_ok();

    Ok(())
}
