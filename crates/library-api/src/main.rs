use library_api::api::router;

use std::{env::VarError, sync::Arc};

use library_api::Library;

#[tokio::main]
async fn main() {
    let app = router(Arc::new(Library::new()));

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port()))
        .await
        .unwrap();

    axum::serve(listener, app).await.unwrap();
}

fn port() -> u16 {
    match std::env::var("PORT") {
        Ok(port) => port.parse().expect("PORT must be a number from 0 to 65535"),
        Err(VarError::NotPresent) => 3000,
        Err(VarError::NotUnicode(_)) => panic!("PORT must be a number from 0 to 65535"),
    }
}
