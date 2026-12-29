use crate::subsonic::{AuthCredentials, SubsonicClient};
use futures_util::StreamExt;
use resonance_domain::{AppError, AppResult, ErrorCode, StreamQualityMode};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use tokio::fs::{self, OpenOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Debug, Clone)]
pub struct DownloadRequest {
    pub server_id: String,
    pub track_id: String,
    pub part_path: PathBuf,
    pub final_path: PathBuf,
    pub expected_bytes: Option<u64>,
    pub expected_sha256: Option<String>,
}

/// Atomic `.part` resumable download worker with SHA-256 verification before rename.
/// On iOS/Android, long background transfers are handed to `URLSession` / `WorkManager`
/// using the exact same `.part` -> verify -> atomic rename contract.
pub struct DownloadWorker<'a> {
    client: &'a SubsonicClient,
}

impl<'a> DownloadWorker<'a> {
    pub fn new(client: &'a SubsonicClient) -> Self {
        Self { client }
    }

    pub async fn download_original(
        &self,
        creds: &AuthCredentials,
        req: &DownloadRequest,
    ) -> AppResult<(u64, String)> {
        self.download_original_with_progress(creds, req, |_| {})
            .await
    }

    pub async fn download_original_with_progress<F>(
        &self,
        creds: &AuthCredentials,
        req: &DownloadRequest,
        mut on_progress: F,
    ) -> AppResult<(u64, String)>
    where
        F: FnMut(u64),
    {
        let url = self.client.build_stream_url(
            creds,
            &req.track_id,
            StreamQualityMode::Original,
            None,
        )?;
        let _permit = self
            .client
            .stream_semaphore_for(&url)
            .acquire_owned()
            .await
            .map_err(|_| AppError::new(ErrorCode::Cancelled, "download gate closed", false))?;

        let mut existing_bytes = fs::metadata(&req.part_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        if let Some(expected) = req.expected_bytes {
            if existing_bytes > expected {
                let _ = fs::remove_file(&req.part_path).await;
                existing_bytes = 0;
            }
        }
        on_progress(existing_bytes);

        const MAX_TRANSIENT_ATTEMPTS: u32 = 3;
        let mut attempt = 0;
        loop {
            attempt += 1;
            existing_bytes = fs::metadata(&req.part_path)
                .await
                .map(|m| m.len())
                .unwrap_or(0);
            let mut request = self.client.http().get(url.clone());
            if existing_bytes > 0 {
                request = request.header("Range", format!("bytes={existing_bytes}-"));
            }
            let resp = match request.send().await {
                Ok(resp) => resp,
                Err(_) if attempt < MAX_TRANSIENT_ATTEMPTS => {
                    tokio::time::sleep(std::time::Duration::from_millis(50 * u64::from(attempt)))
                        .await;
                    continue;
                }
                Err(_) => {
                    return Err(AppError::new(
                        ErrorCode::Network,
                        "download request failed",
                        true,
                    ));
                }
            };
            let status = resp.status();
            if status.as_u16() == 416 && existing_bytes > 0 && attempt < 2 {
                let _ = fs::remove_file(&req.part_path).await;
                on_progress(0);
                continue;
            }
            if !status.is_success() {
                let retryable = status.is_server_error();
                if retryable && attempt < MAX_TRANSIENT_ATTEMPTS {
                    tokio::time::sleep(std::time::Duration::from_millis(50 * u64::from(attempt)))
                        .await;
                    continue;
                }
                return Err(AppError::new(
                    ErrorCode::Network,
                    format!("download HTTP {}", status.as_u16()),
                    retryable,
                ));
            }

            let resuming = status.as_u16() == 206 && existing_bytes > 0;
            if resuming {
                let start = resp
                    .headers()
                    .get("content-range")
                    .and_then(|value| value.to_str().ok())
                    .and_then(parse_content_range_start);
                if start != Some(existing_bytes) {
                    return Err(AppError::new(
                        ErrorCode::Network,
                        "server returned an unexpected byte range",
                        true,
                    ));
                }
            }
            let server_total = server_total_bytes(status.as_u16(), &resp);

            if let Some(parent) = req.part_path.parent() {
                fs::create_dir_all(parent).await.map_err(|e| {
                    AppError::new(ErrorCode::Storage, format!("part dir: {e}"), false)
                })?;
            }
            let mut file = OpenOptions::new()
                .create(true)
                .write(true)
                .append(resuming)
                .truncate(!resuming)
                .open(&req.part_path)
                .await
                .map_err(|e| AppError::new(ErrorCode::Storage, format!("part open: {e}"), false))?;

            let mut written = if resuming { existing_bytes } else { 0 };
            let mut stream = resp.bytes_stream();
            let mut interrupted = false;
            while let Some(chunk) = stream.next().await {
                let bytes = match chunk {
                    Ok(bytes) => bytes,
                    Err(_) => {
                        interrupted = true;
                        break;
                    }
                };
                file.write_all(&bytes).await.map_err(|e| {
                    AppError::new(ErrorCode::Storage, format!("part write: {e}"), false)
                })?;
                written += bytes.len() as u64;
                on_progress(written);
            }
            if interrupted {
                let _ = file.flush().await;
                drop(file);
                if attempt < MAX_TRANSIENT_ATTEMPTS {
                    tokio::time::sleep(std::time::Duration::from_millis(50 * u64::from(attempt)))
                        .await;
                    continue;
                }
                return Err(AppError::new(
                    ErrorCode::Network,
                    "stream interrupted",
                    true,
                ));
            }
            file.flush().await.map_err(|e| {
                AppError::new(ErrorCode::Storage, format!("part flush: {e}"), false)
            })?;
            file.sync_all()
                .await
                .map_err(|e| AppError::new(ErrorCode::Storage, format!("part sync: {e}"), false))?;
            drop(file);

            // Verify byte length and compute SHA-256 before atomic rename.
            let total_len = fs::metadata(&req.part_path)
                .await
                .map(|m| m.len())
                .map_err(|e| {
                    AppError::new(ErrorCode::Storage, format!("verify stat: {e}"), false)
                })?;
            let expected_total = req.expected_bytes.or(server_total);
            if let Some(expected) = expected_total {
                if total_len < expected {
                    return Err(AppError::new(
                        ErrorCode::Network,
                        "incomplete download byte length",
                        true,
                    ));
                }
                if total_len > expected {
                    let _ = fs::remove_file(&req.part_path).await;
                    return Err(AppError::new(
                        ErrorCode::Storage,
                        "download exceeded expected byte length",
                        false,
                    ));
                }
            }
            let digest = sha256_file(&req.part_path).await?;
            if let Some(ref exp_sha) = req.expected_sha256 {
                if !digest.eq_ignore_ascii_case(exp_sha) {
                    let _ = fs::remove_file(&req.part_path).await;
                    return Err(AppError::new(
                        ErrorCode::Storage,
                        "checksum mismatch — removed corrupt part",
                        true,
                    ));
                }
            }

            if let Some(parent) = req.final_path.parent() {
                let _ = fs::create_dir_all(parent).await;
            }
            fs::rename(&req.part_path, &req.final_path)
                .await
                .map_err(|e| {
                    AppError::new(ErrorCode::Storage, format!("atomic rename: {e}"), false)
                })?;

            return Ok((total_len, digest));
        }
    }
}

fn parse_content_range_start(value: &str) -> Option<u64> {
    let spec = value.strip_prefix("bytes ")?;
    let (start, _) = spec.split_once('-')?;
    start.parse().ok()
}

fn server_total_bytes(status: u16, resp: &reqwest::Response) -> Option<u64> {
    if status == 206 {
        let header = resp.headers().get("content-range")?.to_str().ok()?;
        let (_, total) = header.rsplit_once('/')?;
        return total.parse().ok();
    }
    let len = resp.content_length()?;
    Some(len)
}

async fn sha256_file(path: &std::path::Path) -> AppResult<String> {
    let mut file = fs::File::open(path)
        .await
        .map_err(|e| AppError::new(ErrorCode::Storage, format!("verify read: {e}"), false))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .await
            .map_err(|e| AppError::new(ErrorCode::Storage, format!("verify read: {e}"), false))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}
