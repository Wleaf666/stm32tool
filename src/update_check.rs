use std::{
    env, fs,
    fs::OpenOptions,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Duration,
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::cli::AutoCheckMode;
use crate::update::{self, CURRENT_TAG, ReleaseVersion};

const HTTP_TIMEOUT: Duration = Duration::from_secs(3);
const DISABLE_ENV: &str = "STM32TOOL_NO_UPDATE_CHECK";

#[derive(Deserialize, Serialize)]
struct Configuration {
    enabled: bool,
}

/// Check for a newer fork release before running an ordinary command, unless opted out.
pub fn before_command() -> Result<()> {
    if env::var_os(DISABLE_ENV).is_some() {
        return Ok(());
    }
    let enabled = configuration_path().map_or(Ok(true), |path| {
        read_configuration(&path).with_context(|| format!("failed to read {}", path.display()))
    });
    preflight(enabled, CURRENT_TAG, fetch_latest, io::stderr().lock())
}

fn fetch_latest() -> Result<ReleaseVersion> {
    // The OS resolver may block beyond the HTTP deadline; bound the CLI's wait as well.
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::Builder::new().spawn(move || {
        let _ = sender.send(update::latest_version(HTTP_TIMEOUT));
    })?;
    receiver
        .recv_timeout(HTTP_TIMEOUT)
        .context("could not get a response within the update-check deadline")?
}

fn preflight(
    enabled: Result<bool>,
    current_tag: &str,
    fetch: impl FnOnce() -> Result<ReleaseVersion>,
    mut stderr: impl Write,
) -> Result<()> {
    let check = || {
        if !enabled? {
            return Ok(None);
        }
        let current = ReleaseVersion::parse(current_tag)?;
        let latest = fetch()?;
        Ok::<_, anyhow::Error>((latest > current).then_some(latest))
    };

    match check() {
        Ok(Some(latest)) => anyhow::bail!(
            "New stm32tool release available: {current_tag} -> {latest}. \
             Run `stm32tool update` to install it before retrying."
        ),
        Ok(None) => {}
        Err(error) => {
            let _ = writeln!(
                stderr,
                "warning: Could not verify the latest stm32tool release from Wleaf666/stm32tool: \
                 {error:#}. Continuing."
            );
        }
    }
    Ok(())
}

/// Explicit local-only configuration; unlike automatic work, errors are actionable.
pub fn configure(mode: AutoCheckMode) -> Result<()> {
    let path = configuration_path()?;
    match mode {
        AutoCheckMode::On | AutoCheckMode::Off => {
            let enabled = matches!(mode, AutoCheckMode::On);
            atomic_write(&path, &Configuration { enabled }).with_context(|| {
                format!(
                    "failed to save update-check configuration: {}",
                    path.display()
                )
            })?;
            writeln!(
                io::stdout().lock(),
                "Automatic update checks: {} ({}).",
                if enabled { "on" } else { "off" },
                path.display()
            )?;
        }
        AutoCheckMode::Status => {
            let enabled = read_configuration(&path).with_context(|| {
                format!(
                    "invalid update-check configuration at {}; automatic checks are disabled; \
                     use `stm32tool update --auto-check on` or `off` to replace it",
                    path.display()
                )
            })?;
            writeln!(
                io::stdout().lock(),
                "Automatic update checks: {} ({}).",
                if enabled { "on" } else { "off" },
                path.display()
            )?;
        }
    }
    writeln!(
        io::stdout().lock(),
        "{DISABLE_ENV}: {}. Its presence overrides the saved setting for automatic checks; \
         explicit `stm32tool update --check` is unaffected.",
        if env::var_os(DISABLE_ENV).is_some() {
            "set (automatic checks disabled)"
        } else {
            "not set"
        }
    )?;
    Ok(())
}

fn read_configuration(path: &Path) -> Result<bool> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice::<Configuration>(&bytes)?.enabled),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error.into()),
    }
}

fn absolute_environment_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn configuration_path() -> Result<PathBuf> {
    #[cfg(windows)]
    let root = absolute_environment_path("APPDATA");
    #[cfg(not(windows))]
    let root = absolute_environment_path("XDG_CONFIG_HOME")
        .or_else(|| absolute_environment_path("HOME").map(|home| home.join(".config")));
    root.map(|root| root.join("stm32tool/update-check.json"))
        .context("cannot locate user configuration: an absolute APPDATA (Windows), or XDG_CONFIG_HOME/HOME (Linux), is required; no project-directory fallback is used")
}

fn atomic_write(path: &Path, value: &Configuration) -> Result<()> {
    let parent = path
        .parent()
        .context("state file has no parent directory")?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(".update-check-{:016x}.tmp", rand::random::<u64>()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result = (|| -> Result<()> {
        serde_json::to_writer(&mut file, value)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_fork_release_blocks_with_update_instructions() {
        for (installed, latest) in [("v0.7.1", "v0.7.1-fix1"), ("v0.7.1-fix2", "v0.7.1-fix10")] {
            let mut stderr = Vec::new();
            let error = preflight(
                Ok(true),
                installed,
                || ReleaseVersion::parse(latest),
                &mut stderr,
            )
            .unwrap_err()
            .to_string();
            assert!(error.contains(&format!("{installed} -> {latest}")));
            assert!(error.contains("`stm32tool update`"));
            assert!(stderr.is_empty());
        }
    }

    #[test]
    fn an_installed_tag_at_least_as_new_as_the_latest_allows_the_command() {
        for latest in ["v0.7.1-fix10", "v0.7.1-fix9", "v0.7.1", "v0.7.0-fix99"] {
            let mut stderr = Vec::new();
            preflight(
                Ok(true),
                "v0.7.1-fix10",
                || ReleaseVersion::parse(latest),
                &mut stderr,
            )
            .unwrap();
            assert!(stderr.is_empty());
        }
    }

    #[test]
    fn unreachable_or_unverifiable_release_warns_and_allows_the_command() {
        for latest in [
            Err(anyhow::anyhow!("offline")),
            ReleaseVersion::parse("v9.0.0-rc1"),
        ] {
            let mut stderr = Vec::new();
            preflight(Ok(true), "v0.7.1", || latest, &mut stderr).unwrap();
            let warning = String::from_utf8(stderr).unwrap();
            assert!(warning.starts_with("warning: Could not verify"));
            assert!(warning.contains("Continuing."));
        }
    }

    #[test]
    fn saved_opt_out_skips_the_network_entirely() {
        let directory = env::temp_dir().join(format!(
            "stm32tool-update-test-{:016x}",
            rand::random::<u64>()
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("update-check.json");
        let default_enabled = read_configuration(&path).unwrap();
        atomic_write(&path, &Configuration { enabled: false }).unwrap();
        let enabled = read_configuration(&path);
        fs::remove_dir_all(&directory).unwrap();

        assert!(default_enabled);
        let mut stderr = Vec::new();
        preflight(
            enabled,
            "v0.7.1",
            || panic!("disabled configuration must not query releases"),
            &mut stderr,
        )
        .unwrap();
        assert!(stderr.is_empty());
    }
}
