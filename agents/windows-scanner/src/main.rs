use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{anyhow, bail, Context, Result};
use chrono::{DateTime, Utc};
use reqwest::{Client, Url};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::process::Command;
use sysinfo::{Disks, System};
use uuid::Uuid;

#[cfg(windows)]
#[derive(Debug, Deserialize)]
struct WindowsSystemIdentity {
    manufacturer: Option<String>,
    model: Option<String>,
}

#[cfg(windows)]
fn collect_device_identity() -> (Option<String>, Option<String>) {
    // Static PowerShell command: no user-controlled input is interpolated.
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$ErrorActionPreference='Stop'; Get-CimInstance -ClassName Win32_ComputerSystem | Select-Object Manufacturer,Model | ConvertTo-Json -Compress",
        ])
        .output();
    let Ok(output) = output else {
        return (None, None);
    };
    if !output.status.success() {
        return (None, None);
    }
    let Ok(identity) = serde_json::from_slice::<WindowsSystemIdentity>(&output.stdout) else {
        return (None, None);
    };
    let clean = |value: Option<String>| {
        value.and_then(|item| {
            let item = item.trim().to_owned();
            if item.is_empty()
                || item.eq_ignore_ascii_case("system manufacturer")
                || item.eq_ignore_ascii_case("system product name")
                || item.eq_ignore_ascii_case("to be filled by o.e.m.")
                || item.eq_ignore_ascii_case("default string")
                || item.eq_ignore_ascii_case("not specified")
            {
                None
            } else {
                Some(item)
            }
        })
    };
    (clean(identity.manufacturer), clean(identity.model))
}

#[cfg(not(windows))]
fn collect_device_identity() -> (Option<String>, Option<String>) {
    (None, None)
}

#[cfg(windows)]
mod token_protection {
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
        slice,
    };

    use anyhow::{bail, Result};
    use windows_sys::Win32::Foundation::{GetLastError, LocalFree, HLOCAL};
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_LOCAL_MACHINE,
        CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: plain.len() as u32,
            pbData: plain.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };

        let success = unsafe {
            CryptProtectData(
                &input,
                null(),
                null(),
                null::<c_void>(),
                null(),
                CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if success == 0 {
            bail!("Windows DPAPI protection failed with error {}", unsafe {
                GetLastError()
            });
        }

        let protected =
            unsafe { slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
        unsafe {
            LocalFree(output.pbData as HLOCAL);
        }
        Ok(protected)
    }

    pub fn unprotect(protected: &[u8]) -> Result<String> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: protected.len() as u32,
            pbData: protected.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        let mut description = null_mut();

        let success = unsafe {
            CryptUnprotectData(
                &input,
                &mut description,
                null(),
                null::<c_void>(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if success == 0 {
            bail!("Windows DPAPI unprotection failed with error {}", unsafe {
                GetLastError()
            });
        }

        let plain =
            unsafe { slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
        unsafe {
            LocalFree(output.pbData as HLOCAL);
            if !description.is_null() {
                LocalFree(description as HLOCAL);
            }
        }
        Ok(String::from_utf8(plain)?)
    }
}

#[cfg(not(windows))]
mod token_protection {
    use anyhow::{bail, Result};

    pub fn protect(_plain: &[u8]) -> Result<Vec<u8>> {
        bail!("DPAPI token provisioning is available only on Windows")
    }

    pub fn unprotect(_protected: &[u8]) -> Result<String> {
        bail!("DPAPI token files can be decrypted only on Windows")
    }
}

const SYNC_BATCH_SIZE: usize = 100;
const SCAN_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const JOB_POLL_INTERVAL: Duration = Duration::from_secs(15 * 60);
const SYNC_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Clone)]
struct Config {
    server_url: Url,
    agent_token: String,
    queue_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ObservationInput {
    idempotency_key: Uuid,
    observed_at: DateTime<Utc>,
    hostname: String,
    manufacturer: Option<String>,
    model: Option<String>,
    os_name: Option<String>,
    os_version: Option<String>,
    cpu_name: Option<String>,
    memory_bytes: i64,
    storage_bytes: i64,
}

#[derive(Debug, Deserialize)]
struct ScanRunResponse {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct ClaimedScanJob {
    job_id: Uuid,
    external_run_id: Uuid,
    batch_name: String,
}

#[derive(Debug, Deserialize)]
struct BatchResponse {
    accepted: usize,
    duplicates: usize,
    rejected: usize,
    rejections: Vec<Rejection>,
}

#[derive(Debug, Deserialize)]
struct Rejection {
    idempotency_key: Uuid,
    reason: String,
}

#[derive(Debug)]
struct LegacyQueueRow {
    idempotency_key: String,
    payload: String,
    state: String,
    last_error: Option<String>,
    attempts: i64,
    next_attempt_at: String,
    queued_at: String,
}

#[derive(Debug)]
struct LocalScanRun {
    external_run_id: Uuid,
    started_at: DateTime<Utc>,
    server_scan_id: Option<Uuid>,
    job_id: Option<Uuid>,
    completed_at: Option<String>,
    job_completed: bool,
}

#[derive(Debug)]
struct QueuedObservation {
    idempotency_key: Uuid,
    payload: ObservationInput,
}

fn load_config() -> Result<Config> {
    let server = env::var("SAI_SERVER_URL")
        .context("SAI_SERVER_URL must point to the school inventory server")?;
    let server_url = Url::parse(&server).context("SAI_SERVER_URL is not a valid URL")?;
    let host = server_url
        .host_str()
        .ok_or_else(|| anyhow!("SAI_SERVER_URL has no host"))?;
    let is_loopback = matches!(host, "localhost" | "127.0.0.1" | "::1");
    let insecure_lan_allowed = env::var("SAI_ALLOW_INSECURE_LAN")
        .map(|value| value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if server_url.scheme() != "https" && server_url.scheme() != "http" {
        bail!("SAI_SERVER_URL must use HTTPS or HTTP");
    }
    if server_url.scheme() != "https" && !is_loopback && !insecure_lan_allowed {
        bail!("plain HTTP is disabled for LAN hosts; use HTTPS or explicitly set SAI_ALLOW_INSECURE_LAN=true on a trusted isolated test network");
    }
    if !server_url.username().is_empty()
        || server_url.password().is_some()
        || server_url.query().is_some()
        || server_url.fragment().is_some()
    {
        bail!("SAI_SERVER_URL must not contain credentials, query parameters, or a fragment");
    }

    let agent_token = load_agent_token()?;
    if !(32..=128).contains(&agent_token.len()) {
        bail!("SAI_AGENT_TOKEN has an invalid length");
    }

    let queue_path = env::var_os("SAI_AGENT_QUEUE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(default_queue_path);

    Ok(Config {
        server_url,
        agent_token,
        queue_path,
    })
}

fn default_queue_path() -> PathBuf {
    if let Some(program_data) = env::var_os("PROGRAMDATA") {
        PathBuf::from(program_data)
            .join("SchoolAssetIntelligence")
            .join("queue.sqlite")
    } else {
        PathBuf::from("sai-agent-queue.sqlite")
    }
}

fn default_token_path() -> PathBuf {
    if let Some(program_data) = env::var_os("PROGRAMDATA") {
        PathBuf::from(program_data)
            .join("SchoolAssetIntelligence")
            .join("agent-token.dpapi")
    } else {
        PathBuf::from("sai-agent-token.dpapi")
    }
}

fn token_file_path() -> PathBuf {
    env::var_os("SAI_AGENT_TOKEN_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(default_token_path)
}

fn load_agent_token() -> Result<String> {
    if let Ok(token) = env::var("SAI_AGENT_TOKEN") {
        return Ok(token);
    }
    let path = token_file_path();
    let protected = fs::read(&path)
        .with_context(|| format!("could not read protected agent token {}", path.display()))?;
    token_protection::unprotect(&protected)
}

fn store_agent_token(token: &str) -> Result<()> {
    if !(32..=128).contains(&token.len()) {
        bail!("agent token has an invalid length");
    }
    let protected = token_protection::protect(token.as_bytes())?;
    let path = token_file_path();
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, protected)
        .with_context(|| format!("could not write protected token {}", path.display()))?;
    println!("Protected agent token saved to {}", path.display());
    println!("The raw token was not written to disk.");
    Ok(())
}

fn provision_token() -> Result<()> {
    let token = rpassword::prompt_password("Paste the one-time scanner agent token: ")?;
    store_agent_token(&token)
}

fn provision_token_from_stdin() -> Result<()> {
    let mut token = String::new();
    std::io::stdin().read_to_string(&mut token)?;
    store_agent_token(token.trim())
}

fn endpoint(base: &Url, path: &str) -> Result<Url> {
    let mut url = base.clone();
    let base_path = url.path().trim_end_matches('/');
    url.set_path(&format!("{base_path}{path}"));
    Ok(url)
}

fn has_column(connection: &Connection, table: &str, column: &str) -> Result<bool> {
    let mut statement = connection.prepare(&format!("PRAGMA table_info({table})"))?;
    let names = statement
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(names.iter().any(|name| name == column))
}

fn open_queue(path: &Path) -> Result<Connection> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("could not create queue directory {}", parent.display()))?;
    }
    let connection = Connection::open(path)
        .with_context(|| format!("could not open local queue {}", path.display()))?;
    connection.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS local_scan_runs (
            external_run_id TEXT PRIMARY KEY,
            started_at TEXT NOT NULL,
            server_scan_id TEXT,
            completed_at TEXT,
            job_id TEXT,
            job_completed_at TEXT
        );

        CREATE TABLE IF NOT EXISTS pending_observations (
            idempotency_key TEXT PRIMARY KEY,
            external_run_id TEXT NOT NULL REFERENCES local_scan_runs(external_run_id),
            payload_json TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'sent', 'rejected')),
            last_error TEXT,
            created_at TEXT NOT NULL,
            attempts INTEGER NOT NULL DEFAULT 0,
            next_attempt_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );

        CREATE INDEX IF NOT EXISTS pending_observations_run_status_idx
            ON pending_observations (external_run_id, status);
        ",
    )?;
    // Additive migrations preserve existing offline observations and scan history.
    for (column, definition) in [("job_id", "TEXT"), ("job_completed_at", "TEXT")] {
        if !has_column(&connection, "local_scan_runs", column)? {
            connection.execute(
                &format!("ALTER TABLE local_scan_runs ADD COLUMN {column} {definition}"),
                [],
            )?;
        }
    }
    for (column, definition) in [
        ("attempts", "INTEGER NOT NULL DEFAULT 0"),
        (
            "next_attempt_at",
            "TEXT NOT NULL DEFAULT '1970-01-01 00:00:00'",
        ),
    ] {
        if !has_column(&connection, "pending_observations", column)? {
            connection.execute(
                &format!("ALTER TABLE pending_observations ADD COLUMN {column} {definition}"),
                [],
            )?;
        }
    }
    Ok(connection)
}

fn import_legacy_queue(source_path: &Path, target_path: &Path) -> Result<usize> {
    if !source_path.is_file() {
        bail!(
            "legacy queue database does not exist: {}",
            source_path.display()
        );
    }
    let source_identity = source_path
        .canonicalize()
        .with_context(|| format!("could not resolve legacy queue {}", source_path.display()))?;
    if target_path.exists()
        && source_identity
            == target_path
                .canonicalize()
                .unwrap_or_else(|_| target_path.to_path_buf())
    {
        bail!("legacy source and canonical queue refer to the same file");
    }

    let legacy = Connection::open_with_flags(
        source_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .with_context(|| {
        format!(
            "could not open legacy queue {} read-only",
            source_path.display()
        )
    })?;
    let mut statement = legacy.prepare(
        "SELECT idempotency_key, payload, state, last_error, attempts, next_attempt_at, queued_at
         FROM observation_queue ORDER BY queued_at ASC",
    ).context("legacy database does not contain the expected observation_queue schema")?;
    let rows = statement.query_map([], |row| {
        Ok(LegacyQueueRow {
            idempotency_key: row.get(0)?,
            payload: row.get(1)?,
            state: row.get(2)?,
            last_error: row.get(3)?,
            attempts: row.get(4)?,
            next_attempt_at: row.get(5)?,
            queued_at: row.get(6)?,
        })
    })?;
    let mut imported_rows = Vec::new();
    for row in rows {
        let row = row?;
        let payload: ObservationInput = serde_json::from_str(&row.payload).with_context(|| {
            format!(
                "legacy observation {} has an invalid payload",
                row.idempotency_key
            )
        })?;
        if payload.idempotency_key.to_string() != row.idempotency_key {
            bail!(
                "legacy observation key does not match its payload: {}",
                row.idempotency_key
            );
        }
        if row.state != "pending" && row.state != "rejected" {
            bail!(
                "legacy observation {} has unsupported state '{}'",
                row.idempotency_key,
                row.state
            );
        }
        imported_rows.push((row, payload));
    }
    drop(statement);
    drop(legacy);

    let mut target = open_queue(target_path)?;
    target.execute_batch(
        "CREATE TABLE IF NOT EXISTS legacy_queue_imports (
            source_path TEXT PRIMARY KEY NOT NULL,
            imported_at TEXT NOT NULL,
            imported_count INTEGER NOT NULL
        );",
    )?;
    let already_imported: bool = target.query_row(
        "SELECT EXISTS(SELECT 1 FROM legacy_queue_imports WHERE source_path = ?1)",
        [source_identity.to_string_lossy().as_ref()],
        |row| row.get(0),
    )?;
    if already_imported {
        bail!("this legacy queue has already been imported; refusing a duplicate migration");
    }

    let external_run_id = Uuid::new_v4();
    let started_at = Utc::now();
    let transaction = target.transaction()?;
    transaction.execute(
        "INSERT INTO local_scan_runs (external_run_id, started_at) VALUES (?1, ?2)",
        params![external_run_id.to_string(), started_at.to_rfc3339()],
    )?;
    for (row, payload) in &imported_rows {
        let existing: Option<String> = transaction
            .query_row(
                "SELECT payload_json FROM pending_observations WHERE idempotency_key = ?1",
                [&row.idempotency_key],
                |record| record.get(0),
            )
            .optional()?;
        let payload_json = serde_json::to_string(payload)?;
        if let Some(existing_payload) = existing {
            if existing_payload != payload_json {
                bail!(
                    "idempotency key collision with different payload: {}",
                    row.idempotency_key
                );
            }
            continue;
        }
        transaction.execute(
            "INSERT INTO pending_observations (
                idempotency_key, external_run_id, payload_json, status, last_error,
                created_at, attempts, next_attempt_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                row.idempotency_key,
                external_run_id.to_string(),
                payload_json,
                row.state,
                row.last_error,
                row.queued_at,
                row.attempts.max(0),
                row.next_attempt_at,
            ],
        )?;
    }
    transaction.execute(
        "INSERT INTO legacy_queue_imports (source_path, imported_at, imported_count) VALUES (?1, ?2, ?3)",
        params![source_identity.to_string_lossy(), Utc::now().to_rfc3339(), imported_rows.len() as i64],
    )?;
    transaction.commit()?;
    Ok(imported_rows.len())
}

fn collect_local_observation() -> ObservationInput {
    let mut system = System::new_all();
    system.refresh_all();

    let hostname = System::host_name().unwrap_or_else(|| "unknown-host".to_owned());
    let os_name = System::name();
    let os_version = System::long_os_version().or_else(System::os_version);
    let cpu_name = system
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_owned());

    let (manufacturer, model) = collect_device_identity();
    let disks = Disks::new_with_refreshed_list();
    let storage_bytes = disks
        .list()
        .iter()
        .filter(|disk| !disk.is_removable())
        .map(|disk| disk.total_space())
        .sum::<u64>()
        .min(i64::MAX as u64) as i64;

    ObservationInput {
        idempotency_key: Uuid::new_v4(),
        observed_at: Utc::now(),
        hostname,
        manufacturer,
        model,
        os_name,
        os_version,
        cpu_name,
        memory_bytes: system.total_memory().min(i64::MAX as u64) as i64,
        storage_bytes,
    }
}

fn enqueue_observation(
    connection: &mut Connection,
    external_run_id: Uuid,
    started_at: DateTime<Utc>,
    job_id: Option<Uuid>,
    observation: &ObservationInput,
) -> Result<()> {
    let transaction = connection.transaction()?;
    transaction.execute(
        "INSERT OR IGNORE INTO local_scan_runs (external_run_id, started_at, job_id) VALUES (?1, ?2, ?3)",
        params![external_run_id.to_string(), started_at.to_rfc3339(), job_id.map(|id| id.to_string())],
    )?;
    transaction.execute(
        "
        INSERT OR IGNORE INTO pending_observations (
            idempotency_key, external_run_id, payload_json, created_at
        ) VALUES (?1, ?2, ?3, ?4)
        ",
        params![
            observation.idempotency_key.to_string(),
            external_run_id.to_string(),
            serde_json::to_string(observation)?,
            Utc::now().to_rfc3339(),
        ],
    )?;
    transaction.commit()?;
    Ok(())
}

fn pending_scan_runs(connection: &Connection) -> Result<Vec<LocalScanRun>> {
    let mut statement = connection.prepare(
        "SELECT external_run_id, started_at, server_scan_id, job_id, completed_at, job_completed_at
         FROM local_scan_runs
         WHERE completed_at IS NULL OR (job_id IS NOT NULL AND job_completed_at IS NULL)
         ORDER BY started_at ASC",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<String>>(5)?,
        ))
    })?;
    let mut runs = Vec::new();
    for row in rows {
        let (external_id, started_at, server_id, job_id, completed_at, job_completed_at) = row?;
        runs.push(LocalScanRun {
            external_run_id: Uuid::parse_str(&external_id)?,
            started_at: DateTime::parse_from_rfc3339(&started_at)?.with_timezone(&Utc),
            server_scan_id: server_id.map(|value| Uuid::parse_str(&value)).transpose()?,
            job_id: job_id.map(|value| Uuid::parse_str(&value)).transpose()?,
            completed_at,
            job_completed: job_completed_at.is_some(),
        });
    }
    Ok(runs)
}

fn pending_observations(
    connection: &Connection,
    external_run_id: Uuid,
) -> Result<Vec<QueuedObservation>> {
    let mut statement = connection.prepare(
        "
        SELECT idempotency_key, payload_json
        FROM pending_observations
        WHERE external_run_id = ?1 AND status = 'pending'
          AND next_attempt_at <= CURRENT_TIMESTAMP
        ORDER BY created_at ASC
        ",
    )?;
    let rows = statement.query_map([external_run_id.to_string()], |row| {
        let id: String = row.get(0)?;
        let payload: String = row.get(1)?;
        Ok((id, payload))
    })?;

    let mut observations = Vec::new();
    for row in rows {
        let (id, payload) = row?;
        observations.push(QueuedObservation {
            idempotency_key: Uuid::parse_str(&id)?,
            payload: serde_json::from_str(&payload)?,
        });
    }
    Ok(observations)
}

fn print_queue_status(connection: &Connection) -> Result<()> {
    let pending_count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM pending_observations WHERE status = 'pending'",
        [],
        |row| row.get(0),
    )?;
    let rejected_count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM pending_observations WHERE status = 'rejected'",
        [],
        |row| row.get(0),
    )?;
    println!("Outbox: {pending_count} pending, {rejected_count} rejected");

    let mut statement = connection.prepare(
        "SELECT idempotency_key, last_error, attempts
         FROM pending_observations WHERE status = 'rejected'
         ORDER BY created_at ASC LIMIT 100",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (key, reason, attempts) = row?;
        println!(
            "REJECTED {key} (attempts: {attempts}): {}",
            reason.unwrap_or_else(|| "no reason supplied".into())
        );
    }
    Ok(())
}

async fn sync_queue(config: &Config, connection: &mut Connection) -> Result<()> {
    let client = Client::builder().timeout(Duration::from_secs(20)).build()?;

    for run in pending_scan_runs(connection)? {
        if run.completed_at.is_some() {
            if let Some(job_id) = run.job_id.filter(|_| !run.job_completed) {
                let url = endpoint(
                    &config.server_url,
                    &format!("/api/v1/agent/jobs/{job_id}/complete"),
                )?;
                client.post(url).bearer_auth(&config.agent_token)
                    .json(&serde_json::json!({ "scan_run_id": run.server_scan_id, "succeeded": true }))
                    .send().await.context("could not acknowledge completed batch job")?
                    .error_for_status().context("server rejected batch job acknowledgement")?;
                connection.execute(
                    "UPDATE local_scan_runs SET job_completed_at = ?1 WHERE external_run_id = ?2",
                    params![Utc::now().to_rfc3339(), run.external_run_id.to_string()],
                )?;
            }
            continue;
        }
        let scan_id = match run.server_scan_id {
            Some(id) => id,
            None => {
                let url = endpoint(&config.server_url, "/api/v1/agent/scans")?;
                let response = client
                    .post(url)
                    .bearer_auth(&config.agent_token)
                    .json(&serde_json::json!({
                        "external_run_id": run.external_run_id,
                        "started_at": run.started_at,
                    }))
                    .send()
                    .await
                    .context("could not start remote scan run")?
                    .error_for_status()
                    .context("server rejected scan-run creation")?;
                let remote: ScanRunResponse = response.json().await?;
                connection.execute(
                    "UPDATE local_scan_runs SET server_scan_id = ?1 WHERE external_run_id = ?2",
                    params![remote.id.to_string(), run.external_run_id.to_string()],
                )?;
                remote.id
            }
        };

        let queued = pending_observations(connection, run.external_run_id)?;
        for batch in queued.chunks(SYNC_BATCH_SIZE) {
            // Reserve a bounded exponential retry before network I/O so crashes
            // and offline periods cannot create a tight retry loop.
            for item in batch {
                connection.execute(
                    "UPDATE pending_observations SET attempts = attempts + 1,
                     next_attempt_at = datetime('now', '+' || min(900, (15 * (1 << min(attempts, 6))) + abs(random() % 16)) || ' seconds')
                     WHERE idempotency_key = ?1 AND status = 'pending'",
                    [item.idempotency_key.to_string()],
                )?;
            }
            let observations: Vec<ObservationInput> =
                batch.iter().map(|item| item.payload.clone()).collect();
            let url = endpoint(
                &config.server_url,
                &format!("/api/v1/agent/scans/{scan_id}/observations"),
            )?;
            let response = client
                .post(url)
                .bearer_auth(&config.agent_token)
                .json(&serde_json::json!({ "observations": observations }))
                .send()
                .await
                .context("could not submit observation batch; local queue is retained")?
                .error_for_status()
                .context("server rejected observation batch; local queue is retained")?;
            let result: BatchResponse = response.json().await?;
            let accounted = result.accepted + result.duplicates + result.rejected;
            if accounted != batch.len() || result.rejections.len() != result.rejected {
                bail!("server batch accounting mismatch: submitted {}, accepted {}, duplicates {}, rejected {}", batch.len(), result.accepted, result.duplicates, result.rejected);
            }
            let rejected: std::collections::HashMap<Uuid, String> = result
                .rejections
                .into_iter()
                .map(|item| (item.idempotency_key, item.reason))
                .collect();

            let transaction = connection.transaction()?;
            for item in batch {
                if let Some(reason) = rejected.get(&item.idempotency_key) {
                    transaction.execute(
                        "
                        UPDATE pending_observations
                        SET status = 'rejected', last_error = ?1
                        WHERE idempotency_key = ?2
                        ",
                        params![reason, item.idempotency_key.to_string()],
                    )?;
                } else {
                    transaction.execute(
                        "
                        UPDATE pending_observations
                        SET status = 'sent', last_error = NULL
                        WHERE idempotency_key = ?1
                        ",
                        [item.idempotency_key.to_string()],
                    )?;
                }
            }
            transaction.commit()?;

            println!(
                "Scan {}: accepted {}, duplicates {}, rejected {}",
                run.external_run_id, result.accepted, result.duplicates, result.rejected
            );
        }

        let pending_count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM pending_observations WHERE external_run_id = ?1 AND status = 'pending'",
            [run.external_run_id.to_string()],
            |row| row.get(0),
        )?;

        if pending_count == 0 {
            let url = endpoint(
                &config.server_url,
                &format!("/api/v1/agent/scans/{scan_id}/complete"),
            )?;
            client
                .post(url)
                .bearer_auth(&config.agent_token)
                .send()
                .await
                .context("could not complete remote scan run")?
                .error_for_status()
                .context("server rejected scan completion")?;
            connection.execute(
                "UPDATE local_scan_runs SET completed_at = ?1 WHERE external_run_id = ?2",
                params![Utc::now().to_rfc3339(), run.external_run_id.to_string()],
            )?;
            if let Some(job_id) = run.job_id {
                let url = endpoint(
                    &config.server_url,
                    &format!("/api/v1/agent/jobs/{job_id}/complete"),
                )?;
                client
                    .post(url)
                    .bearer_auth(&config.agent_token)
                    .json(&serde_json::json!({ "scan_run_id": scan_id, "succeeded": true }))
                    .send()
                    .await
                    .context("could not acknowledge completed batch job")?
                    .error_for_status()
                    .context("server rejected batch job acknowledgement")?;
                connection.execute(
                    "UPDATE local_scan_runs SET job_completed_at = ?1 WHERE external_run_id = ?2",
                    params![Utc::now().to_rfc3339(), run.external_run_id.to_string()],
                )?;
            }
        }
    }

    Ok(())
}

async fn claim_scan_job(config: &Config, client: &Client) -> Option<ClaimedScanJob> {
    let url = match endpoint(&config.server_url, "/api/v1/agent/jobs/next") {
        Ok(url) => url,
        Err(error) => {
            eprintln!("Batch job polling skipped: {error:#}");
            return None;
        }
    };
    match client
        .post(url)
        .bearer_auth(&config.agent_token)
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => {
            match response.json::<Option<ClaimedScanJob>>().await {
                Ok(job) => job,
                Err(error) => {
                    eprintln!("Batch job response ignored: {error}");
                    None
                }
            }
        }
        Ok(response) => {
            eprintln!("Batch job polling deferred: HTTP {}", response.status());
            None
        }
        Err(error) => {
            eprintln!("Batch job polling unavailable; continuing standalone: {error}");
            None
        }
    }
}

async fn scan_once(config: &Config, connection: &mut Connection, claim_job: bool) -> Result<()> {
    let client = Client::builder().timeout(Duration::from_secs(20)).build()?;
    let claimed_job = if claim_job {
        claim_scan_job(config, &client).await
    } else {
        None
    };
    // A scheduled job check-in must not create a standalone inventory run
    // when the server has no batch work for this device.
    if claim_job && claimed_job.is_none() {
        println!("No batch job is currently available");
        // Scheduled check-ins also drain observations collected during outages.
        if let Err(error) = sync_queue(config, connection).await {
            eprintln!("Queue sync deferred; local observations are retained: {error:#}");
        }
        return Ok(());
    }

    let started_at = Utc::now();
    let external_run_id = claimed_job
        .as_ref()
        .map(|job| job.external_run_id)
        .unwrap_or_else(Uuid::new_v4);
    if let Some(job) = &claimed_job {
        println!("Claimed batch job {} ({})", job.job_id, job.batch_name);
    }
    let observation = collect_local_observation();
    enqueue_observation(
        connection,
        external_run_id,
        started_at,
        claimed_job.as_ref().map(|job| job.job_id),
        &observation,
    )?;

    println!(
        "Queued local observation {} for {}",
        observation.idempotency_key, observation.hostname
    );

    if let Err(error) = sync_queue(config, connection).await {
        eprintln!("Network sync deferred; observation remains in the local outbox: {error:#}");
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let command = env::args().nth(1).unwrap_or_else(|| "scan".to_owned());
    if command == "version" || command == "--version" {
        println!("sai-scanner {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if command == "provision" {
        return provision_token();
    }
    if command == "provision-stdin" {
        return provision_token_from_stdin();
    }

    if command == "import-legacy" {
        let source = env::args()
            .nth(2)
            .context("usage: sai-scanner import-legacy <legacy-agent.db>")?;
        let target = env::var_os("SAI_AGENT_QUEUE_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(default_queue_path);
        let imported = import_legacy_queue(Path::new(&source), &target)?;
        println!(
            "Imported {imported} legacy observation(s) into {}",
            target.display()
        );
        return Ok(());
    }

    if command == "status" || command == "--status" {
        let path = env::var_os("SAI_AGENT_QUEUE_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(default_queue_path);
        let connection = open_queue(&path)?;
        print_queue_status(&connection)?;
        return Ok(());
    }

    let config = load_config()?;
    let mut connection = open_queue(&config.queue_path)?;

    match command.as_str() {
        "scan" => scan_once(&config, &mut connection, false).await?,
        "check-in" => scan_once(&config, &mut connection, true).await?,
        "sync" => sync_queue(&config, &mut connection).await?,
        "run" => {
            let mut scan_ticks = tokio::time::interval(SCAN_INTERVAL);
            let mut job_ticks = tokio::time::interval(JOB_POLL_INTERVAL);
            let mut sync_ticks = tokio::time::interval(SYNC_INTERVAL);
            scan_ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            job_ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            sync_ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

            // Interval's first tick is immediate. Consume it so each independent
            // cadence starts after the initial startup work below.
            scan_ticks.tick().await;
            job_ticks.tick().await;
            sync_ticks.tick().await;

            if let Err(error) = scan_once(&config, &mut connection, false).await {
                eprintln!("Initial scan failed: {error:#}");
            }
            if let Err(error) = sync_queue(&config, &mut connection).await {
                eprintln!("Initial queue sync deferred: {error:#}");
            }

            loop {
                tokio::select! {
                    _ = scan_ticks.tick() => {
                        if let Err(error) = scan_once(&config, &mut connection, false).await {
                            eprintln!("Scheduled scan failed: {error:#}");
                        }
                    }
                    _ = job_ticks.tick() => {
                        if let Err(error) = scan_once(&config, &mut connection, true).await {
                            eprintln!("Batch job check-in failed: {error:#}");
                        }
                    }
                    _ = sync_ticks.tick() => {
                        if let Err(error) = sync_queue(&config, &mut connection).await {
                            eprintln!("Queue sync deferred; retry will be attempted: {error:#}");
                        }
                    }
                }
            }
        }
        _ => {
            bail!("unknown command; use scan, check-in, sync, run, status, or import-legacy <path>")
        }
    }

    println!("Local queue: {}", config.queue_path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(label: &str) -> PathBuf {
        env::temp_dir().join(format!("sai-{label}-{}.sqlite", Uuid::new_v4()))
    }

    #[test]
    fn legacy_queue_migrates_without_losing_pending_observations() -> Result<()> {
        let path = temp_db("migration");
        let legacy = Connection::open(&path)?;
        legacy.execute_batch(
            "CREATE TABLE local_scan_runs (
                external_run_id TEXT PRIMARY KEY, started_at TEXT NOT NULL,
                server_scan_id TEXT, completed_at TEXT
             );
             CREATE TABLE pending_observations (
                idempotency_key TEXT PRIMARY KEY,
                external_run_id TEXT NOT NULL REFERENCES local_scan_runs(external_run_id),
                payload_json TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'pending'
                    CHECK (status IN ('pending', 'sent', 'rejected')),
                last_error TEXT, created_at TEXT NOT NULL
             );",
        )?;
        let run_id = Uuid::new_v4();
        let key = Uuid::new_v4();
        legacy.execute(
            "INSERT INTO local_scan_runs (external_run_id, started_at) VALUES (?1, ?2)",
            params![run_id.to_string(), Utc::now().to_rfc3339()],
        )?;
        legacy.execute(
            "INSERT INTO pending_observations (idempotency_key, external_run_id, payload_json, created_at) VALUES (?1, ?2, '{}', ?3)",
            params![key.to_string(), run_id.to_string(), Utc::now().to_rfc3339()],
        )?;
        drop(legacy);

        let migrated = open_queue(&path)?;
        assert!(has_column(&migrated, "local_scan_runs", "job_id")?);
        assert!(has_column(
            &migrated,
            "local_scan_runs",
            "job_completed_at"
        )?);
        assert!(has_column(&migrated, "pending_observations", "attempts")?);
        assert!(has_column(
            &migrated,
            "pending_observations",
            "next_attempt_at"
        )?);
        let preserved: i64 = migrated.query_row(
            "SELECT COUNT(*) FROM pending_observations WHERE idempotency_key = ?1 AND status = 'pending'",
            [key.to_string()],
            |row| row.get(0),
        )?;
        assert_eq!(preserved, 1);
        drop(migrated);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = fs::remove_file(path.with_extension("sqlite-shm"));
        Ok(())
    }

    #[test]
    fn legacy_agent_outbox_import_preserves_pending_and_rejected_rows() -> Result<()> {
        let source = temp_db("legacy-agent");
        let target = temp_db("canonical-import");
        let legacy = Connection::open(&source)?;
        legacy.execute_batch(
            "CREATE TABLE observation_queue (
                idempotency_key TEXT PRIMARY KEY NOT NULL,
                payload TEXT NOT NULL,
                state TEXT NOT NULL DEFAULT 'pending',
                last_error TEXT,
                attempts INTEGER NOT NULL DEFAULT 0,
                next_attempt_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                queued_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );",
        )?;
        for (state, error, attempts) in [
            ("pending", None, 4_i64),
            ("rejected", Some("invalid model"), 7_i64),
        ] {
            let observation = ObservationInput {
                idempotency_key: Uuid::new_v4(),
                observed_at: Utc::now(),
                hostname: format!("legacy-{state}"),
                manufacturer: Some("Vendor".into()),
                model: Some("Laptop".into()),
                os_name: Some("Windows".into()),
                os_version: Some("11".into()),
                cpu_name: Some("CPU".into()),
                memory_bytes: 8_000_000_000,
                storage_bytes: 256_000_000_000,
            };
            legacy.execute(
                "INSERT INTO observation_queue (idempotency_key, payload, state, last_error, attempts, next_attempt_at, queued_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, '2000-01-01 00:00:00', '2025-01-01 00:00:00')",
                params![observation.idempotency_key.to_string(), serde_json::to_string(&observation)?, state, error, attempts],
            )?;
        }
        drop(legacy);

        assert_eq!(import_legacy_queue(&source, &target)?, 2);
        let imported = open_queue(&target)?;
        let counts: (i64, i64) = imported.query_row(
            "SELECT SUM(status = 'pending'), SUM(status = 'rejected') FROM pending_observations",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        assert_eq!(counts, (1, 1));
        let metadata: (i64, String, Option<String>) = imported.query_row(
            "SELECT attempts, next_attempt_at, last_error FROM pending_observations WHERE status = 'rejected'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        assert_eq!(
            metadata,
            (
                7,
                "2000-01-01 00:00:00".into(),
                Some("invalid model".into())
            )
        );
        assert!(import_legacy_queue(&source, &target).is_err());
        drop(imported);
        for path in [&source, &target] {
            let _ = fs::remove_file(path);
            let _ = fs::remove_file(path.with_extension("sqlite-wal"));
            let _ = fs::remove_file(path.with_extension("sqlite-shm"));
        }
        Ok(())
    }

    #[test]
    fn claimed_job_and_retry_metadata_survive_queue_reopen() -> Result<()> {
        let path = temp_db("job-recovery");
        let run_id = Uuid::new_v4();
        let job_id = Uuid::new_v4();
        {
            let connection = open_queue(&path)?;
            connection.execute(
                "INSERT INTO local_scan_runs (external_run_id, started_at, job_id) VALUES (?1, ?2, ?3)",
                params![run_id.to_string(), Utc::now().to_rfc3339(), job_id.to_string()],
            )?;
            connection.execute(
                "INSERT INTO pending_observations (idempotency_key, external_run_id, payload_json, attempts, next_attempt_at, created_at) VALUES (?1, ?2, '{}', 3, '2000-01-01 00:00:00', ?3)",
                params![Uuid::new_v4().to_string(), run_id.to_string(), Utc::now().to_rfc3339()],
            )?;
        }
        let reopened = open_queue(&path)?;
        let job: String = reopened.query_row(
            "SELECT job_id FROM local_scan_runs WHERE external_run_id = ?1",
            [run_id.to_string()],
            |row| row.get(0),
        )?;
        assert_eq!(job, job_id.to_string());
        let attempts: i64 = reopened.query_row(
            "SELECT attempts FROM pending_observations WHERE external_run_id = ?1",
            [run_id.to_string()],
            |row| row.get(0),
        )?;
        assert_eq!(attempts, 3);
        assert_eq!(pending_scan_runs(&reopened)?.len(), 1);
        drop(reopened);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = fs::remove_file(path.with_extension("sqlite-shm"));
        Ok(())
    }
}
