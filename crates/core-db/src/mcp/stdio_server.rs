use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::error::ApiError;
use crate::mcp::router::{handle_mcp_request, parse_error_response, JsonRpcRequest};
use crate::state::AppState;

pub async fn run_stdio_server(state: &AppState) -> Result<(), ApiError> {
    let stdin = tokio::io::stdin();
    let mut reader = BufReader::new(stdin).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = reader.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<JsonRpcRequest>(trimmed) {
            Ok(request) => {
                if request.id.is_none() {
                    let _ = handle_mcp_request(state, request).await;
                    continue;
                }
                handle_mcp_request(state, request).await
            }
            Err(error) => parse_error_response(format!("invalid JSON: {error}")),
        };
        let mut encoded = serde_json::to_string(&response)?;
        encoded.push('\n');
        stdout.write_all(encoded.as_bytes()).await?;
        stdout.flush().await?;
    }
    Ok(())
}
