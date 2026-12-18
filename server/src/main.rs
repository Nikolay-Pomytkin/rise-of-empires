use rise_server::Config;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let config = Config::from_env()?;
    if config.allowed_origins.is_empty() {
        tracing::warn!("ALLOWED_ORIGINS is not set: any website may connect to this server");
    }
    if config.database_url.is_none() {
        tracing::info!("DATABASE_URL is not set: usage reports are not kept");
    }
    match (&config.stats_token, &config.database_url) {
        (Some(_), Some(_)) => tracing::info!("the stats page is at /stats"),
        (Some(_), None) => tracing::warn!("STATS_TOKEN is set without DATABASE_URL: no stats"),
        (None, _) => tracing::info!("STATS_TOKEN is not set: there is no stats page"),
    }
    if let Some(dir) = &config.stats_admin_dir {
        tracing::info!(dir = %dir, "stats admin UI directory configured");
    }
    for line in rise_server::mail::at_start(&config) {
        match line {
            Ok(line) => tracing::info!("{line}"),
            Err(line) => tracing::warn!("{line}"),
        }
    }
    let listener = TcpListener::bind(config.bind).await?;
    tracing::info!(
        address = %listener.local_addr()?,
        protocol_version = protocol::PROTOCOL_VERSION,
        "listening"
    );

    rise_server::serve(listener, config, stop_signal()).await?;
    tracing::info!("stopped");
    Ok(())
}

/// Completes on Ctrl-C or, on Unix, when the process is asked to terminate.
async fn stop_signal() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = interrupt => {}
        _ = terminate => {}
    }
}
