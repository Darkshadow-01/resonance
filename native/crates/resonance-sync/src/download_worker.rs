use crate::subsonic::{AuthCredentials, SubsonicClient};
use futures_util::StreamExt;
use resonance_domain::{AppError, AppResult, ErrorCode, StreamQualityMode};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use tokio::fs::{self, OpenOptions};
use tokio::io::AsyncWriteExt;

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
        let _permit = self
            .client
            .stream_semaphore()
            .acquire_owned()
            .await
            .map_err(|_| AppError::new(ErrorCode::Cancelled, "download gate closed", false))?;

        let existing_bytes = fs::metadata(&req.part_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);

        let url = self
            .client
            .build_stream_url(creds, &req.track_id, StreamQualityMode::Original, None)?;

        let mut request = self.client.http().get(url);
        if existing_bytes > 0 {
            request = request.header("Range", format!("bytes={existing_bytes}-"));
        }

        let resp = request
            .send()
            .await
            .map_err(|_| AppError::new(ErrorCode::Network, "download request failed", true))?;

        let resuming = resp.status().as_u16() == 206 && existing_bytes > 0;
        if !resp.status().is_success() {
            return Err(AppError::new(
                ErrorCode::Network,
                format!("download HTTP {}", resp.status().as_u16()),
                resp.status().is_server_error(),
            ));
        }

        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(resuming)
            .truncate(!resuming)
            .open(&req.part_path)
            .await
            .map_err(|e| AppError::new(ErrorCode::Storage, format!("part open: {e}"), false))?;

        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk
                .map_err(|_| AppError::new(ErrorCode::Network, "stream interrupted", true))?;
            file.write_all(&bytes)
                .await
                .map_err(|e| AppError::new(ErrorCode::Storage, format!("part write: {e}"), false))?;
        }
        file.flush()
            .await
            .map_err(|e| AppError::new(ErrorCode::Storage, format!("part flush: {e}"), false))?;
        drop(file);

        // Verify byte length and compute SHA-256 before atomic rename.
        let bytes = fs::read(&req.part_path)
            .await
            .map_err(|e| AppError::new(ErrorCode::Storage, format!("verify read: {e}"), false))?;
        let total_len = bytes.len() as u64;
        if let Some(expected) = req.expected_bytes {
            if total_len != expected {
                return Err(AppError::new(
                    ErrorCode::Network,
                    "incomplete download byte length",
                    true,
                ));
            }
        }
        let digest = hex::encode(Sha256::digest(&bytes));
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
            .map_err(|e| AppError::new(ErrorCode::Storage, format!("atomic rename: {e}"), false))?;

        Ok((total_len, digest))
    }
}
