#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// One canned HTTP response.
#[derive(Clone)]
pub struct MockResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub content_type: String,
    pub delay: Duration,
}

impl MockResponse {
    /// Returns a 200 JSON response with the serialized value.
    pub fn json(value: &Value) -> Self {
        Self {
            status: 200,
            body: serde_json::to_vec(value).expect("serialize mock JSON"),
            content_type: "application/json".to_string(),
            delay: Duration::ZERO,
        }
    }

    /// Returns a 200 plain-text response.
    pub fn text(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            body: body.into().into_bytes(),
            content_type: "text/plain; charset=utf-8".to_string(),
            delay: Duration::ZERO,
        }
    }

    /// Changes the HTTP status code.
    pub fn status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }

    /// Adds a response delay.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
}

struct MockState {
    routes: HashMap<String, MockResponse>,
    requests: Vec<String>,
}

/// A tiny HTTP/1.1 server for tests. It records request targets and returns
/// canned responses. It binds to `127.0.0.1` on an ephemeral port.
pub struct MockServer {
    base_url: String,
    state: Arc<Mutex<MockState>>,
    task: JoinHandle<()>,
}

impl MockServer {
    /// Starts a mock server with the given route table.
    pub async fn start<I, S>(routes: I) -> Self
    where
        I: IntoIterator<Item = (S, MockResponse)>,
        S: Into<String>,
    {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("bind mock server");
        let addr = listener.local_addr().expect("mock server address");
        let routes = routes
            .into_iter()
            .map(|(path, response)| (path.into(), response))
            .collect();
        let state = Arc::new(Mutex::new(MockState {
            routes,
            requests: Vec::new(),
        }));
        let task_state = state.clone();
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let state = task_state.clone();
                tokio::spawn(async move {
                    handle_connection(stream, state).await;
                });
            }
        });
        Self {
            base_url: format!("http://{addr}"),
            state,
            task,
        }
    }

    /// Base URL without a trailing slash.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Replaces or adds a route.
    pub fn set_route(&self, path: impl Into<String>, response: MockResponse) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .routes
            .insert(path.into(), response);
    }

    /// Returns the recorded request targets in arrival order.
    pub fn requests(&self) -> Vec<String> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .requests
            .clone()
    }

    /// Waits until at least `count` requests arrived, then returns the log.
    pub async fn wait_for_requests(&self, count: usize, timeout: Duration) -> Vec<String> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let requests = self.requests();
            if requests.len() >= count {
                return requests;
            }
            if tokio::time::Instant::now() >= deadline {
                panic!("expected at least {count} requests, got {requests:?}");
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn handle_connection(mut stream: TcpStream, state: Arc<Mutex<MockState>>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        match stream.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 32 * 1024 {
                    break;
                }
            }
            Err(_) => return,
        }
    }

    let text = String::from_utf8_lossy(&buf);
    let Some(first_line) = text.lines().next() else {
        return;
    };
    let mut parts = first_line.split_whitespace();
    let _method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("").to_string();

    let route = {
        let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
        state.requests.push(target.clone());
        let path = target.split('?').next().unwrap_or(&target);
        state
            .routes
            .get(&target)
            .or_else(|| state.routes.get(path))
            .cloned()
    };

    let response = route.unwrap_or_else(|| MockResponse {
        status: 404,
        body: b"{\"error\":\"not found\"}".to_vec(),
        content_type: "application/json".to_string(),
        delay: Duration::ZERO,
    });

    if !response.delay.is_zero() {
        tokio::time::sleep(response.delay).await;
    }

    let headers = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        response.status,
        reason_phrase(response.status),
        response.content_type,
        response.body.len()
    );
    if stream.write_all(headers.as_bytes()).await.is_ok()
        && stream.write_all(&response.body).await.is_ok()
    {
        let _ = stream.flush().await;
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        404 => "Not Found",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    }
}
