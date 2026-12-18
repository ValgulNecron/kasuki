mod api;

use api::state::AppState;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use shared::cache::CacheInterface;
use shared::config::Config;
use std::sync::Arc;
use tracing::{error, info};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
	let config = Config::new().map_err(|e| {
		eprintln!("failed to load config: {}", e);
		e
	})?;

	let _sentry_guard = config.sentry_url.as_deref().map(|url| {
		let mut options = sentry::ClientOptions::default();
		options.release = sentry::release_name!();
		let guard = sentry::init((url, options));
		println!("Sentry initialized successfully");
		guard
	});

	let sentry_layer = sentry::integrations::tracing::layer();
	tracing_subscriber::registry()
		.with(sentry_layer)
		.with(tracing_subscriber::fmt::layer())
		.init();
	info!("starting api-server");

	let jwt_secret_bytes = STANDARD.decode(&config.api.oauth.jwt_secret).map_err(|e| {
		error!(error = %e, "invalid base64 jwt secret in config");
		anyhow::anyhow!("Invalid base64 JWT secret: {}", e)
	})?;
	info!("jwt secret validated");

	let config = Arc::new(config);

	let db = config.db.connect().await.map_err(|e| {
		error!(error = %e, "failed to connect to database");
		e
	})?;
	info!("database connected");

	let user_cache = CacheInterface::from_config_or_default(&config.cache, "user").await;

	let state = AppState::new(config, db, jwt_secret_bytes, user_cache).map_err(|e| {
		error!(error = %e, "failed to initialize api state");
		e
	})?;

	api::start_api_server(state).await;

	Ok(())
}
