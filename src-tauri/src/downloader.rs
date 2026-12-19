use futures_util::StreamExt;
use reqwest::Client;
use sha1::{Digest as Sha1Digest, Sha1};
use sha2::Sha256;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::fs::{self, File};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

#[derive(Debug, Clone)]
pub struct DownloadTask {
    pub label: String,
    pub url: String,
    pub dest: std::path::PathBuf,
    pub size: u64,
    pub sha256: Option<String>,
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DownloadProgress {
    pub done_files: usize,
    pub total_files: usize,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
    pub current_file: String,
}

pub fn make_http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent("CobbleMMO-Launcher/2.0 (+https://tienda-cobblemmo.pages.dev)")
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(180))
        .pool_max_idle_per_host(12)
        .build()
        .map_err(|e| format!("Error creando cliente HTTP: {}", e))
}

/// Downloads a single file atomically via `.part` with retries and optional hash verification.
pub async fn download_one(
    client: &Client,
    task: &DownloadTask,
    cancel: &AtomicBool,
    bytes_counter: Option<&Arc<AtomicU64>>,
) -> Result<(), String> {
    if let Some(parent) = task.dest.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("mkdir {}: {}", parent.display(), e))?;
    }

    let tmp_name = format!(
        "{}.part",
        task.dest
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
    );
    let tmp_path = task.dest.with_file_name(tmp_name);

    let max_retries = 3;
    let mut last_err = String::new();

    for attempt in 1..=max_retries {
        if cancel.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&tmp_path).await;
            return Err("Cancelado".to_string());
        }

        let mut written_this_attempt: u64 = 0;
        let res: Result<(), String> = async {
            let resp = client
                .get(&task.url)
                .send()
                .await
                .map_err(|e| format!("GET {}: {}", task.label, e))?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {} en {}", resp.status(), task.label));
            }

            let mut file = File::create(&tmp_path)
                .await
                .map_err(|e| format!("create {}: {}", task.label, e))?;
            let mut sha256_hasher = task.sha256.as_ref().map(|_| Sha256::new());
            let mut sha1_hasher = task.sha1.as_ref().map(|_| Sha1::new());

            let mut stream = resp.bytes_stream();
            while let Some(chunk) = stream.next().await {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Cancelado".to_string());
                }
                let bytes = chunk.map_err(|e| format!("stream {}: {}", task.label, e))?;
                file.write_all(&bytes)
                    .await
                    .map_err(|e| format!("write {}: {}", task.label, e))?;
                if let Some(h) = sha256_hasher.as_mut() {
                    h.update(&bytes);
                }
                if let Some(h) = sha1_hasher.as_mut() {
                    h.update(&bytes);
                }
                let len = bytes.len() as u64;
                written_this_attempt += len;
                if let Some(c) = bytes_counter {
                    c.fetch_add(len, Ordering::Relaxed);
                }
            }
            file.flush()
                .await
                .map_err(|e| format!("flush {}: {}", task.label, e))?;
            drop(file);

            if let (Some(expected), Some(h)) = (&task.sha256, sha256_hasher) {
                if !expected.is_empty() {
                    let got = hex::encode(h.finalize());
                    if !got.eq_ignore_ascii_case(expected) {
                        return Err(format!("SHA-256 inválido en {}", task.label));
                    }
                }
            }
            if let (Some(expected), Some(h)) = (&task.sha1, sha1_hasher) {
                if !expected.is_empty() {
                    let got = hex::encode(h.finalize());
                    if !got.eq_ignore_ascii_case(expected) {
                        return Err(format!("SHA-1 inválido en {}", task.label));
                    }
                }
            }

            // Replace destination (clear read-only attribute if present on Windows)
            if task.dest.exists() {
                let _ = clear_readonly(&task.dest);
                let _ = fs::remove_file(&task.dest).await;
            }
            fs::rename(&tmp_path, &task.dest)
                .await
                .map_err(|e| format!("rename {}: {}", task.label, e))?;
            Ok(())
        }
        .await;

        match res {
            Ok(()) => return Ok(()),
            Err(e) => {
                // Roll back bytes counted in a failed attempt so progress stays accurate
                if let Some(c) = bytes_counter {
                    c.fetch_sub(written_this_attempt, Ordering::Relaxed);
                }
                let _ = fs::remove_file(&tmp_path).await;
                last_err = e;
                if cancel.load(Ordering::Relaxed) {
                    return Err("Cancelado".to_string());
                }
                if attempt < max_retries {
                    tokio::time::sleep(Duration::from_millis(700 * attempt as u64)).await;
                }
            }
        }
    }

    Err(last_err)
}

fn clear_readonly(path: &Path) -> std::io::Result<()> {
    let mut perms = std::fs::metadata(path)?.permissions();
    if perms.readonly() {
        perms.set_readonly(false);
        std::fs::set_permissions(path, perms)?;
    }
    Ok(())
}

/// Runs downloads in parallel bounded by `concurrency`, emitting throttled progress updates.
pub async fn download_batch<F>(
    client: &Client,
    tasks: Vec<DownloadTask>,
    concurrency: usize,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Vec<(String, String)>
where
    F: FnMut(DownloadProgress) + Send + 'static,
{
    let total_files = tasks.len();
    if total_files == 0 {
        return Vec::new();
    }

    let total_bytes: u64 = tasks.iter().map(|t| t.size).sum();
    let done_files = Arc::new(AtomicUsize::new(0));
    let done_bytes = Arc::new(AtomicU64::new(0));
    let sem = Arc::new(Semaphore::new(concurrency.max(1)));
    let started = Instant::now();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(String, Option<String>)>();

    // Progress reporter task
    let done_files_p = done_files.clone();
    let done_bytes_p = done_bytes.clone();
    let reporter = tokio::spawn(async move {
        let mut errors = Vec::new();
        let mut last_emit = Instant::now() - Duration::from_secs(1);
        while let Some((label, err)) = rx.recv().await {
            if let Some(msg) = err {
                errors.push((label.clone(), msg));
            }
            let df = done_files_p.load(Ordering::Relaxed);
            if df == total_files || last_emit.elapsed() >= Duration::from_millis(90) {
                let db = done_bytes_p.load(Ordering::Relaxed);
                let elapsed = started.elapsed().as_secs_f64().max(0.05);
                let speed = (db as f64 / elapsed) as u64;
                on_progress(DownloadProgress {
                    done_files: df,
                    total_files,
                    done_bytes: db,
                    total_bytes: total_bytes.max(db),
                    speed_bps: speed,
                    current_file: label,
                });
                last_emit = Instant::now();
            }
        }
        errors
    });

    let mut handles = Vec::with_capacity(total_files);
    for task in tasks {
        let client = client.clone();
        let sem = sem.clone();
        let cancel = cancel.clone();
        let done_files = done_files.clone();
        let done_bytes = done_bytes.clone();
        let tx = tx.clone();

        handles.push(tokio::spawn(async move {
            let _permit = match sem.acquire_owned().await {
                Ok(p) => p,
                Err(_) => return,
            };
            if cancel.load(Ordering::Relaxed) {
                done_files.fetch_add(1, Ordering::Relaxed);
                let _ = tx.send((task.label, Some("Cancelado".to_string())));
                return;
            }
            let res = download_one(&client, &task, &cancel, Some(&done_bytes)).await;
            done_files.fetch_add(1, Ordering::Relaxed);
            match res {
                Ok(()) => {
                    let _ = tx.send((task.label, None));
                }
                Err(e) => {
                    let _ = tx.send((task.label, Some(e)));
                }
            }
        }));
    }
    drop(tx);

    for h in handles {
        let _ = h.await;
    }

    reporter.await.unwrap_or_default()
}
