use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use axum::{
    Router,
    http::StatusCode,
    routing::{get, post},
};
use clap::Parser;

#[derive(Parser, Debug)]
struct Args {
    #[arg(short, long, default_value_t = 9001)]
    port: u16,
    #[arg(short, long, default_value_t = 0)]
    delay: u64,
    #[arg(short, long, default_value_t = 0.0)]
    fail_rate: f32,
}

#[tokio::main]
async fn main() {
    let args = Args::parse();

    let healthy = Arc::new(AtomicBool::new(true));
    let healthy_on = healthy.clone();
    let healthy_off = healthy.clone();

    let app = Router::new()
        .route(
            "/",
            get(move || async move {
                tokio::time::sleep(Duration::from_millis(args.delay)).await;

                let roll: f32 = rand::random();
                if roll < args.fail_rate {
                    return (StatusCode::INTERNAL_SERVER_ERROR, "failed".to_string());
                }

                (StatusCode::OK, format!("Hello from {}", args.port))
            }),
        )
        .route(
            "/health",
            get(move || async move {
                if healthy.load(Ordering::Relaxed) {
                    (StatusCode::OK, "ok".to_string())
                } else {
                    (
                        StatusCode::SERVICE_UNAVAILABLE,
                        "service unavailable".to_string(),
                    )
                }
            }),
        )
        .route(
            "/health/on",
            post(move || async move {
                healthy_on.store(true, Ordering::Relaxed);
                "health on"
            }),
        )
        .route(
            "/health/off",
            post(move || async move {
                healthy_off.store(false, Ordering::Relaxed);
                "health off"
            }),
        );

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", args.port))
        .await
        .unwrap();

    println!("Listening on http://0.0.0.0:{}", args.port);
    axum::serve(listener, app).await.unwrap();
}
