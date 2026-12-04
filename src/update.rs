use crate::cli::UpdateArgs;
use anyhow::{Context, anyhow, bail};
use dialoguer::Confirm;
use semver::{BuildMetadata, Prerelease, Version};
use serde::{Deserialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fmt::{self, Write as _};
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use tracing::{debug, info, warn};

const RELEASE_API_URL: &str = "https://api.github.com/repos/Wleaf666/stm32tool/releases/latest";
const RELEASE_DOWNLOAD_URL: &str = "https://github.com/Wleaf666/stm32tool/releases/download";
pub(crate) const CURRENT_TAG: &str = match option_env!("STM32TOOL_RELEASE_TAG") {
    Some(tag) => tag,
    None => concat!("v", env!("CARGO_PKG_VERSION")),
};
const DOWNLOAD_CHUNK_SIZE: usize = 64 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct ReleaseVersion {
    base: Version,
    fix: Option<u64>,
}

impl ReleaseVersion {
    pub(crate) fn parse(tag: &str) -> anyhow::Result<Self> {
        let parse = || {
            let tag = tag.strip_prefix('v')?;
            let (base, fix) = match tag.split_once("-fix") {
                Some((base, fix)) if fix.bytes().all(|byte| byte.is_ascii_digit()) => {
                    (base, Some(fix.parse::<u64>().ok()?))
                }
                Some(_) => return None,
                None => (tag, None),
            };
            let base = Version::parse(base).ok()?;
            (base.pre == Prerelease::EMPTY && base.build == BuildMetadata::EMPTY)
                .then_some(Self { base, fix })
        };
        parse().with_context(|| format!("Unsupported release tag {tag:?}; expected vX.Y.Z[-fixN]"))
    }
}

impl fmt::Display for ReleaseVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{}", self.base)?;
        if let Some(fix) = self.fix {
            write!(f, "-fix{fix}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct Release<A> {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: A,
}

impl<A> Release<A> {
    fn version(&self) -> anyhow::Result<ReleaseVersion> {
        if self.draft || self.prerelease {
            bail!("Latest release is not a formal published release");
        }
        ReleaseVersion::parse(&self.tag_name)
    }
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

pub fn run(args: UpdateArgs) -> anyhow::Result<()> {
    debug!(?args, "Running update command");

    info!("Checking the latest stm32tool release from Wleaf666/stm32tool");
    let current = ReleaseVersion::parse(CURRENT_TAG)?;
    if args.check {
        report_latest(
            &current,
            &latest_release::<serde::de::IgnoredAny>(DOWNLOAD_TIMEOUT)?,
        )?;
        return Ok(());
    }

    let release = latest_release::<Vec<ReleaseAsset>>(DOWNLOAD_TIMEOUT)?;
    if !report_latest(&current, &release)? {
        return Ok(());
    }

    let asset = select_asset(&release)?;
    let expected_digest = asset_digest(asset)?;

    if !args.yes {
        if !io::stderr().is_terminal() {
            bail!("Confirmation required but stderr is not a terminal; re-run with --yes");
        }

        let confirmed = Confirm::new()
            .with_prompt(format!("Update stm32tool to {}?", release.tag_name))
            .default(false)
            .interact()
            .unwrap_or(false);

        if !confirmed {
            info!("Update cancelled");
            return Ok(());
        }
    }

    let exe =
        std::env::current_exe().context("Failed to locate the running stm32tool executable")?;
    if is_dev_build_path(&exe) {
        bail!(
            "{} is a Cargo build output; install a release build before running `stm32tool update`",
            exe.display()
        );
    }

    let temp = exe.with_file_name(format!(
        ".stm32tool-{:016x}.new{}",
        rand::random::<u64>(),
        std::env::consts::EXE_SUFFIX
    ));
    let file = fs::File::options()
        .write(true)
        .create_new(true)
        .open(&temp)
        .with_context(|| format!("Failed to create {}", temp.display()))?;

    info!("Downloading {}", asset.name);
    let result = (|| {
        download_asset(asset, &temp, file, &expected_digest)?;
        verify_binary_tag(&temp, &release.tag_name)?;
        debug!(temp = %temp.display(), "Downloaded and verified release asset");
        replace_binary(&temp, &exe)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }

    info!("Updated stm32tool to {}", release.tag_name);
    warn!("Restart any shell or IDE that has the old binary cached in `PATH`.");

    Ok(())
}

fn report_latest<A>(current: &ReleaseVersion, release: &Release<A>) -> anyhow::Result<bool> {
    let latest = release.version()?;
    debug!(%current, %latest, "Resolved local and remote versions");
    if latest > *current {
        info!(
            "New version available: {CURRENT_TAG} -> {}",
            release.tag_name
        );
        Ok(true)
    } else {
        info!(
            "stm32tool is up to date ({CURRENT_TAG}); latest release is {}",
            release.tag_name
        );
        Ok(false)
    }
}

/// Automatic checks and `update --check` do not need to allocate download asset metadata.
pub(crate) fn latest_version(timeout: Duration) -> anyhow::Result<ReleaseVersion> {
    latest_release::<serde::de::IgnoredAny>(timeout)?.version()
}

fn latest_release<A: DeserializeOwned>(timeout: Duration) -> anyhow::Result<Release<A>> {
    let mut response = http_agent(timeout, 0)
        .get(RELEASE_API_URL)
        .header("Accept", "application/vnd.github+json")
        .call()
        .with_context(|| format!("Failed to query {RELEASE_API_URL}"))?;
    if !response.status().is_success() {
        bail!(
            "Unexpected status {} from {RELEASE_API_URL}",
            response.status()
        );
    }
    serde_json::from_reader(response.body_mut().as_reader())
        .context("Failed to read the GitHub release response")
}

/// Verify the digest before running this probe, and the tag before replacing the installed binary.
fn verify_binary_tag(temp: &Path, tag: &str) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(temp, fs::Permissions::from_mode(0o755))
            .with_context(|| format!("Failed to mark {} executable", temp.display()))?;
    }

    let output = Command::new(temp)
        .arg("--version")
        .output()
        .context("Failed to read the downloaded stm32tool version")?;
    let reported = std::str::from_utf8(&output.stdout)?.trim();
    if !output.status.success() || reported.split_whitespace().last() != Some(tag) {
        bail!("Downloaded stm32tool did not report release {tag} (reported {reported:?})");
    }
    Ok(())
}

/// GitHub requires a `User-Agent`; callers bound the complete request separately.
fn http_agent(timeout: Duration, max_redirects: u32) -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .user_agent(concat!("stm32tool/", env!("CARGO_PKG_VERSION")))
            .max_redirects(max_redirects)
            .timeout_global(Some(timeout))
            .build(),
    )
}

/// Streams the asset to `target` while hashing it, then verifies the digest.
fn download_asset(
    asset: &ReleaseAsset,
    target: &Path,
    mut file: fs::File,
    expected_digest: &str,
) -> anyhow::Result<()> {
    let mut response = http_agent(DOWNLOAD_TIMEOUT, 5)
        .get(&asset.browser_download_url)
        .call()
        .with_context(|| format!("Failed to download {}", asset.browser_download_url))?;

    let mut reader = response.body_mut().as_reader();
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; DOWNLOAD_CHUNK_SIZE];

    loop {
        let read = reader
            .read(&mut buffer)
            .with_context(|| format!("Failed while downloading {}", asset.name))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .with_context(|| format!("Failed to write {}", target.display()))?;
    }

    file.sync_all()
        .with_context(|| format!("Failed to flush {}", target.display()))?;

    let actual_digest = to_hex(&hasher.finalize());
    if actual_digest != expected_digest {
        bail!(
            "Checksum mismatch for {}: expected {expected_digest}, got {actual_digest}",
            asset.name
        );
    }
    debug!(digest = %actual_digest, "Verified release asset checksum");

    Ok(())
}

/// Picks the asset published for the current platform.
fn select_asset(release: &Release<Vec<ReleaseAsset>>) -> anyhow::Result<&ReleaseAsset> {
    let expected = asset_name(std::env::consts::OS, &release.tag_name).ok_or_else(|| {
        anyhow!(
            "No release asset is published for {}; update this platform manually",
            std::env::consts::OS
        )
    })?;
    debug!(expected, "Looking for the platform release asset");

    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name == expected)
        .ok_or_else(|| {
            let available = release
                .assets
                .iter()
                .map(|asset| asset.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            anyhow!(
                "Release {} does not contain {expected}; available assets: {available}",
                release.tag_name
            )
        })?;
    let expected_url = format!("{RELEASE_DOWNLOAD_URL}/{}/{expected}", release.tag_name);
    if asset.browser_download_url != expected_url {
        bail!("Release asset {expected} does not have the expected fork download URL");
    }
    Ok(asset)
}

/// Only the platforms that `.github/workflows/publish.yml` builds have assets.
fn asset_name(os: &str, tag: &str) -> Option<String> {
    match os {
        "windows" => Some(format!("stm32tool-windows-{tag}.exe")),
        "linux" => Some(format!("stm32tool-linux-{tag}")),
        _ => None,
    }
}

/// Refuses to install an asset whose digest GitHub does not report.
fn asset_digest(asset: &ReleaseAsset) -> anyhow::Result<String> {
    let digest = asset.digest.as_deref().ok_or_else(|| {
        anyhow!(
            "Release asset {} has no sha256 digest; refusing to install an unverified binary",
            asset.name
        )
    })?;

    parse_sha256_digest(digest)
        .ok_or_else(|| anyhow!("Unsupported digest format for {}: {digest}", asset.name))
}

fn parse_sha256_digest(digest: &str) -> Option<String> {
    let hex = digest.strip_prefix("sha256:")?.to_ascii_lowercase();
    let is_hex = hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_hex.then_some(hex)
}

fn to_hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut hex, "{byte:02x}").expect("writing into a String cannot fail");
    }
    hex
}

/// Cargo output directories are not install locations; replacing them destroys dev builds.
fn is_dev_build_path(exe: &Path) -> bool {
    exe.ancestors()
        .any(|ancestor| ancestor.file_name() == Some(OsStr::new("target")))
}

fn replace_binary(temp: &Path, exe: &Path) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        fs::rename(temp, exe).with_context(|| format!("Failed to replace {}", exe.display()))?;
        Ok(())
    }

    #[cfg(windows)]
    {
        // A running executable cannot be overwritten, but it can be renamed aside.
        let exe_name = exe
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let backup = exe.with_file_name(format!("{exe_name}.old"));
        let _ = fs::remove_file(&backup);

        fs::rename(exe, &backup)
            .with_context(|| format!("Failed to move {} aside", exe.display()))?;
        if let Err(error) = fs::rename(temp, exe) {
            let _ = fs::rename(&backup, exe);
            return Err(error).with_context(|| {
                format!(
                    "Failed to replace {}; restored the previous binary",
                    exe.display()
                )
            });
        }
        debug!(backup = %backup.display(), "Previous binary kept for deletion on the next run");

        Ok(())
    }

    #[cfg(not(any(unix, windows)))]
    {
        bail!("Updating stm32tool is not supported on this platform")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Release, ReleaseAsset, ReleaseVersion, asset_name, is_dev_build_path, parse_sha256_digest,
        select_asset,
    };
    use serde::de::IgnoredAny;
    use std::path::Path;

    #[test]
    fn resolves_platform_asset_names() {
        assert_eq!(
            asset_name("windows", "v0.4.0").as_deref(),
            Some("stm32tool-windows-v0.4.0.exe")
        );
        assert_eq!(
            asset_name("linux", "v0.4.0").as_deref(),
            Some("stm32tool-linux-v0.4.0")
        );
        assert_eq!(asset_name("macos", "v0.4.0"), None);
    }

    #[test]
    fn explicit_update_requires_a_formal_release_tag() {
        for (tag, draft, prerelease) in [
            ("v1.2.3", true, false),
            ("v1.2.3", false, true),
            ("v1.2.3-rc.1", false, false),
            ("v1.2.3+build", false, false),
            ("nightly", false, false),
        ] {
            let release = Release {
                tag_name: tag.into(),
                draft,
                prerelease,
                assets: IgnoredAny,
            };
            assert!(release.version().is_err());
        }
        let release: Release<IgnoredAny> = serde_json::from_str(
            r#"{"tag_name":"v1.2.3-fix10","draft":false,"prerelease":false,"assets":[]}"#,
        )
        .unwrap();
        assert_eq!(
            release.version().unwrap(),
            ReleaseVersion::parse("v1.2.3-fix10").unwrap()
        );
    }

    #[test]
    fn exact_platform_name_and_fork_download_url_are_required() {
        let tag = "v0.7.1-fix10";
        let Some(name) = asset_name(std::env::consts::OS, tag) else {
            return;
        };
        let mut release = Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: vec![ReleaseAsset {
                browser_download_url: format!(
                    "https://github.com/HITSZ-WTRobot/stm32tool/releases/download/{tag}/{name}"
                ),
                name: name.clone(),
                digest: None,
            }],
        };
        assert!(select_asset(&release).is_err());
        let asset = &mut release.assets[0];
        asset.browser_download_url =
            format!("https://github.com/Wleaf666/stm32tool/releases/download/{tag}/{name}");
        assert!(select_asset(&release).is_ok());
        release.assets[0].name.push_str(".zip");
        assert!(select_asset(&release).is_err());
    }

    #[test]
    fn accepts_only_sha256_digests() {
        let hex = "a".repeat(64);
        assert_eq!(
            parse_sha256_digest(&format!("sha256:{hex}")).as_deref(),
            Some(hex.as_str())
        );
        assert_eq!(parse_sha256_digest("sha256:abc"), None);
        assert_eq!(parse_sha256_digest(&hex), None);
        assert_eq!(parse_sha256_digest("md5:abc"), None);
    }

    #[test]
    fn detects_cargo_build_outputs() {
        assert!(is_dev_build_path(Path::new("/repo/target/debug/stm32tool")));
        assert!(is_dev_build_path(Path::new(
            "/repo/target/x86_64-pc-windows-msvc/release/stm32tool.exe"
        )));
        assert!(!is_dev_build_path(Path::new("/usr/local/bin/stm32tool")));
        assert!(!is_dev_build_path(Path::new(
            "/home/user/.local/bin/stm32tool"
        )));
    }
}
