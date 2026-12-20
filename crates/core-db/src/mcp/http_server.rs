use std::net::{Ipv4Addr, SocketAddr};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::error::ApiError;
use crate::mcp::router::{
    handle_mcp_request, parse_error_response, verify_http_bearer, JsonRpcRequest,
};
use crate::state::AppState;

pub struct HttpServerHandle {
    pub addr: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
}

impl HttpServerHandle {
    pub fn shutdown(mut self) {
        if let Some(sender) = self.shutdown.take() {
            let _ = sender.send(());
        }
    }
}

async fn mcp_handler(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let authorization = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok());
    if let Err(error) = verify_http_bearer(&state, authorization) {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": error }))).into_response();
    }
    let request: JsonRpcRequest = match serde_json::from_slice(&body) {
        Ok(request) => request,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(parse_error_response(format!("invalid JSON: {error}"))),
            )
                .into_response();
        }
    };
    let is_notification = request.id.is_none();
    let response = handle_mcp_request(&state, request).await;
    if is_notification {
        return StatusCode::ACCEPTED.into_response();
    }
    (StatusCode::OK, Json(response)).into_response()
}

/// Bind strictly to the IPv4 loopback interface. There is deliberately no host
/// parameter and no CORS wildcard.
pub async fn start_http_server(state: AppState, port: u16) -> Result<HttpServerHandle, ApiError> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|error| ApiError::internal(format!("unable to bind 127.0.0.1:{port}: {error}")))?;
    let addr = listener.local_addr().map_err(|error| {
        ApiError::internal(format!("unable to read MCP listener address: {error}"))
    })?;
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let router = Router::new()
        .route("/mcp", post(mcp_handler))
        .with_state(state);
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await
        {
            eprintln!("[american-grove-mcp] HTTP server stopped: {error}");
        }
    });
    Ok(HttpServerHandle {
        addr,
        shutdown: Some(shutdown_tx),
    })
}
