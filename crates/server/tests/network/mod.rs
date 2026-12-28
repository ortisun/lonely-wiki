//! What the tests of the modules that speak to other servers share: a server on this machine
//! that stands for the other one.
#![allow(dead_code, clippy::missing_panics_doc, clippy::must_use_candidate)]

use axum::Router;

/// Starts a server on this machine, on a port that is free, and gives its address without a
/// `/` at the end. No test asks another machine.
pub async fn listen(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port of this machine is free");
    let address = format!("http://{}", listener.local_addr().expect("the listener has an address"));
    tokio::spawn(async move { axum::serve(listener, router).await });
    address
}
