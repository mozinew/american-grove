use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct McpRuntimeState {
    pub running: bool,
    pub status_message: String,
}

#[derive(Debug, Clone, Default)]
pub struct RuntimeStatus {
    inner: Arc<Mutex<McpRuntimeState>>,
}

impl Default for McpRuntimeState {
    fn default() -> Self {
        Self {
            running: false,
            status_message: "正在启动本地 MCP 服务…".to_string(),
        }
    }
}

impl RuntimeStatus {
    pub fn set(&self, running: bool, message: impl Into<String>) {
        if let Ok(mut guard) = self.inner.lock() {
            *guard = McpRuntimeState {
                running,
                status_message: message.into(),
            };
        }
    }

    pub fn get(&self) -> McpRuntimeState {
        self.inner
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}
