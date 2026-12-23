//! `auth-test --provider-profile <name>` must probe the named profile's own
//! endpoint, not the generic `openai-compatible` slot it runs on. That slot
//! defaults to api.openai.com, so these tests point it at a local decoy.

use super::*;
use crate::cli::provider_init::ProviderChoice;

const PROFILE_ENV: &[&str] = &[
    "JCODE_HOME",
    "GATEWAY_TEST_KEY",
    "JCODE_NAMED_PROVIDER_PROFILE",
    "JCODE_OPENAI_COMPAT_API_BASE",
    "JCODE_OPENAI_COMPAT_API_KEY_NAME",
    "JCODE_OPENAI_COMPAT_DEFAULT_MODEL",
    "JCODE_OPENAI_COMPAT_ENV_FILE",
    "JCODE_OPENAI_COMPAT_LOCAL_ENABLED",
    "JCODE_OPENROUTER_ALLOW_NO_AUTH",
    "JCODE_OPENROUTER_API_BASE",
    "JCODE_OPENROUTER_API_KEY_NAME",
    "JCODE_OPENROUTER_AUTH_HEADER",
    "JCODE_OPENROUTER_AUTH_HEADER_NAME",
    "JCODE_OPENROUTER_CACHE_NAMESPACE",
    "JCODE_OPENROUTER_ENV_FILE",
    "JCODE_OPENROUTER_MODEL",
    "JCODE_OPENROUTER_MODEL_CATALOG",
    "JCODE_OPENROUTER_PROVIDER_FEATURES",
    "JCODE_OPENROUTER_STATIC_MODELS",
    "JCODE_OPENROUTER_TRANSPORT_STATE",
    "JCODE_PROVIDER_PROFILE_ACTIVE",
    "JCODE_PROVIDER_PROFILE_NAME",
];

struct ConfigCacheReset;

impl Drop for ConfigCacheReset {
    fn drop(&mut self) {
        crate::config::invalidate_config_cache();
    }
}

/// Fields drop in order: restore the env, then reload the config from it.
struct ActiveProfile {
    _env: SavedEnv,
    _config: ConfigCacheReset,
    _home: tempfile::TempDir,
}

/// Activate `[providers.gateway]` the way `--provider-profile gateway` does.
fn activate_gateway_profile(base_url: &str, extra_config: &str) -> ActiveProfile {
    let home = tempfile::TempDir::new().expect("temp home");
    std::fs::write(
        home.path().join("config.toml"),
        format!(
            r#"
[providers.gateway]
type = "openai-compatible"
base_url = "{base_url}"
auth = "bearer"
api_key_env = "GATEWAY_TEST_KEY"
requires_api_key = true
{extra_config}
"#
        ),
    )
    .expect("write config");

    let env = SavedEnv::capture(PROFILE_ENV);
    for key in PROFILE_ENV {
        crate::env::remove_var(key);
    }
    crate::env::set_var("JCODE_HOME", home.path());
    crate::env::set_var("GATEWAY_TEST_KEY", "gateway-key");
    crate::env::set_var(
        "JCODE_OPENAI_COMPAT_API_BASE",
        spawn_single_response_http_server(200, r#"{"data":[{"id":"generic-slot-model"}]}"#),
    );
    crate::config::invalidate_config_cache();
    let active = ActiveProfile {
        _env: env,
        _config: ConfigCacheReset,
        _home: home,
    };

    crate::provider_catalog::apply_named_provider_profile_env("gateway").expect("apply profile");
    crate::env::set_var("JCODE_PROVIDER_PROFILE_NAME", "gateway");
    crate::env::set_var("JCODE_PROVIDER_PROFILE_ACTIVE", "1");
    active
}

async fn planned_model() -> Option<String> {
    match auth_test_choice_plan(&ProviderChoice::OpenaiCompatible, None)
        .await
        .expect("choice plan")
    {
        AuthTestChoicePlan::Run { model } => model,
        AuthTestChoicePlan::Skip(detail) => panic!("unexpected skip: {detail}"),
    }
}

#[tokio::test]
async fn profile_default_model_needs_no_discovery() {
    let _env_guard = crate::storage::lock_test_env();
    let _profile = activate_gateway_profile(
        "http://127.0.0.1:1/v1",
        r#"default_model = "gateway-default""#,
    );

    // `None` leaves the choice to the runtime, which applies the profile's
    // `default_model`, as for built-in profiles that declare one.
    assert_eq!(planned_model().await, None);
}

#[tokio::test]
async fn first_configured_model_is_used_without_a_default() {
    let _env_guard = crate::storage::lock_test_env();
    let _profile = activate_gateway_profile(
        "http://127.0.0.1:1/v1",
        "[[providers.gateway.models]]\nid = \"gateway-static\"",
    );

    assert_eq!(planned_model().await.as_deref(), Some("gateway-static"));
}

#[tokio::test]
async fn model_is_discovered_from_the_profile_endpoint() {
    let _env_guard = crate::storage::lock_test_env();
    let gateway = spawn_single_response_http_server(200, r#"{"data":[{"id":"gateway-live"}]}"#);
    let _profile = activate_gateway_profile(&gateway, "");

    assert_eq!(planned_model().await.as_deref(), Some("gateway-live"));
}

#[test]
fn credential_detail_names_the_profile_key() {
    let _env_guard = crate::storage::lock_test_env();
    let _profile = activate_gateway_profile("http://127.0.0.1:1/v1", "");

    assert_eq!(
        crate::auth::AuthStatus::default()
            .method_detail_for_provider(crate::provider_catalog::OPENAI_COMPAT_LOGIN_PROVIDER),
        "API key (`GATEWAY_TEST_KEY`)"
    );
}
