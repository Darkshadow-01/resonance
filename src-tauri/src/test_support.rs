//! Test-only HTTP stub shared by the stream and remote-image test modules.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::subsonic_client::AuthConfig;
use crate::test_helpers::shared::test_auth;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub(crate) struct StubServer {
    pub(crate) addr: SocketAddr,
    hits: Arc<Mutex<Vec<String>>>,
}

impl StubServer {
    pub(crate) fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }

    pub(crate) fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }
}

pub(crate) async fn stub(status_line: &str, headers: &[(&str, &str)], body: Vec<u8>) -> StubServer {
    let status_line = status_line.to_string();
    let headers: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(Mutex::new(Vec::new()));
    let hits_task = hits.clone();

    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let hits = hits_task.clone();
            let headers = headers.clone();
            let body = body.clone();
            let status_line = status_line.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut tmp = [0u8; 1024];
                while head.len() < 64 * 1024 {
                    match sock.read(&mut tmp).await {
                        Ok(0) => break,
                        Ok(n) => {
                            head.extend_from_slice(&tmp[..n]);
                            if head.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                hits.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&head).to_string());

                let mut resp = format!("HTTP/1.1 {status_line}\r\n");
                for (k, v) in &headers {
                    resp.push_str(&format!("{k}: {v}\r\n"));
                }
                resp.push_str(&format!(
                    "Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                ));
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.write_all(&body).await;
            });
        }
    });

    StubServer { addr, hits }
}

pub(crate) fn auth_to(addr: SocketAddr) -> AuthConfig {
    let mut auth = test_auth();
    auth.server_url = format!("http://{addr}");
    auth
}
