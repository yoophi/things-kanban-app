use std::time::Duration;

use tokio::{process::Command, time::timeout};

use crate::domain::error::IntegrationError;

#[cfg(not(windows))]
async fn execute(script: &str) -> Result<std::process::Output, IntegrationError> {
    if !std::path::Path::new("/Applications/Things3.app").exists() {
        return Err(IntegrationError::ThingsNotInstalled);
    }
    Command::new("/usr/bin/osascript")
        .kill_on_drop(true)
        .arg("-e")
        .arg(script)
        .output()
        .await
        .map_err(|_| IntegrationError::ThingsUnavailable)
}

#[cfg(windows)]
async fn execute(script: &str) -> Result<std::process::Output, IntegrationError> {
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt;

    // Only a user-configured OpenSSH host alias is accepted. Keep task text out of argv.
    let host = std::env::var("THINGS_MAC_SSH_HOST")
        .ok()
        .filter(|s| {
            !s.is_empty()
                && !s.starts_with('-')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        .ok_or(IntegrationError::ThingsNotInstalled)?;
    let mut child = Command::new("ssh.exe")
        .args([
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=yes",
            &host,
            "/usr/bin/osascript",
            "-",
        ])
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| IntegrationError::ThingsUnavailable)?;
    let mut input = child
        .stdin
        .take()
        .ok_or(IntegrationError::ThingsUnavailable)?;
    input
        .write_all(script.as_bytes())
        .await
        .map_err(|_| IntegrationError::ThingsUnavailable)?;
    drop(input);
    child
        .wait_with_output()
        .await
        .map_err(|_| IntegrationError::ThingsUnavailable)
}

pub async fn run(script: &str, write: bool) -> Result<String, IntegrationError> {
    let output = timeout(Duration::from_secs(8), execute(script))
        .await
        .map_err(|_| IntegrationError::ThingsUnavailable)??;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("-1743") || stderr.to_lowercase().contains("not authorized") {
            return Err(IntegrationError::AutomationDenied);
        }
        return Err(if write {
            IntegrationError::WriteFailed
        } else {
            IntegrationError::ThingsUnavailable
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn apple_string(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\r', " ")
        .replace('\n', " ")
}
