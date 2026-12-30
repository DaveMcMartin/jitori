use jitori::config::Config;
use jitori::db;
use jitori::language::Language;
use jitori::web::{self, AppState};
use std::sync::Arc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let config = Config::from_env();
    config.validate()?;
    let listen = config.listen_addr.clone();
    let pool = db::connect(&config.database_url, 5).await?;
    db::migrate(&pool).await?;
    if cfg!(debug_assertions) && config.is_development() && db::seed_if_empty(&pool).await? {
        tracing::info!("seeded development database with sample data");
    }
    let language = Arc::new(Language::load(config.mecab_cache_dir.as_deref())?);
    let state = AppState::new(pool, config, language)?;
    let app = web::router(state);
    let listener = tokio::net::TcpListener::bind(&listen).await?;
    tracing::info!(%listen, "listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
