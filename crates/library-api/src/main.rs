use library_api::{PgStore, api::router};

use std::{env::VarError, sync::Arc};

// use library_api::Library;
use tokio::signal;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=debug".into()),
        )
        .init();

    let db_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let store = PgStore::new(&db_url)
        .await
        .expect("failed to connect to the database");

    let app = router(Arc::new(store));

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port()))
        .await
        .unwrap();

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .unwrap();
}

fn port() -> u16 {
    match std::env::var("PORT") {
        Ok(port) => port.parse().expect("PORT must be a number from 0 to 65535"),
        Err(VarError::NotPresent) => 3000,
        Err(VarError::NotUnicode(_)) => panic!("PORT must be a number from 0 to 65535"),
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
