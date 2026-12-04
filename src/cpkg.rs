use crate::boards::Board;
use crate::utils::{command_status, command_status_live, find_single_ioc_file};
use anyhow::{Context, anyhow};
use dialoguer::Confirm;
use std::ffi::OsString;
use std::io::{self, IsTerminal};
use std::process::Command;
use tracing::{debug, info, warn};

const CPKG: &str = "my_cpkg";
const SYNC_HINT: &str =
    "Please run `my_cpkg sync` manually to finish project dependency synchronization.";

/// Direct dependencies every freshly initialized project starts with.
///
/// `memory::StaticObject` replaces the hand-written `UserCode/arena.cpp`
/// bootstrap: new projects get the allocator package instead of a global
/// `operator new` override copied into user code.
const INITIAL_DEPENDENCIES: [&str; 1] = ["memory::StaticObject"];
const WTR_CORE_V2_1_DEPENDENCIES: [&str; 3] = [
    "memory::StaticObject",
    "EthernetPHY::DP83822",
    "EthernetPHY::LwipPlatform",
];

fn initial_dependencies(board: Option<Board>) -> &'static [&'static str] {
    match board {
        Some(Board::WtrCoreV2_1) => &WTR_CORE_V2_1_DEPENDENCIES,
        None => &INITIAL_DEPENDENCIES,
    }
}

pub fn bootstrap_project(force: bool, board: Option<Board>) -> anyhow::Result<()> {
    let dependencies = initial_dependencies(board);
    if !is_available() {
        warn!(
            "{CPKG} is not available in PATH; please add the initial dependencies to the project manually: {}.",
            dependencies.join(", ")
        );
        return Ok(());
    }

    let ioc_file = find_single_ioc_file()?;
    let project_name = ioc_file
        .file_stem()
        .ok_or_else(|| anyhow!("Invalid ioc file name: {}", ioc_file.display()))?
        .to_string_lossy()
        .to_string();
    let ioc_arg: OsString = ioc_file
        .file_name()
        .ok_or_else(|| anyhow!("Invalid ioc file path: {}", ioc_file.display()))?
        .to_os_string();
    debug!(
        project_name,
        ioc_file = %ioc_file.display(),
        force,
        "Preparing my_cpkg bootstrap"
    );

    info!("Initializing {CPKG} project metadata");
    let mut init_command = Command::new(CPKG);
    init_command.arg("init");
    if force {
        init_command.arg("--force");
    }
    init_command
        .arg("--name")
        .arg(&project_name)
        .arg("--ioc")
        .arg(&ioc_arg);
    run_command(init_command, "my_cpkg init")?;

    add_initial_dependencies(dependencies)?;

    offer_sync();

    Ok(())
}

/// Records the selected direct dependencies without network access.
///
/// Offline mode still updates `wtrproject.toml`; a later online `my_cpkg sync`
/// fetches anything that is not already cached.
fn add_initial_dependencies(dependencies: &[&str]) -> anyhow::Result<()> {
    let dependency_names = dependencies.join(" ");
    info!("Adding initial {CPKG} dependencies in offline mode: {dependency_names}");
    let mut command = Command::new(CPKG);
    command.arg("add").arg("--offline").args(dependencies);
    run_command(
        command,
        &format!(
            "{CPKG} add --offline {dependency_names}（若本地或缓存索引不可用，则不支持离线完成）"
        ),
    )
}

/// Asks whether to run `my_cpkg sync` right away.
///
/// The terminal check is mandatory, not cosmetic: `console`'s `Term::read_key`
/// returns `Key::Unknown` forever when the prompt target is not a tty, and
/// `dialoguer::Confirm::interact` loops on `Key::Unknown`, so prompting from a
/// redirected stderr would spin instead of failing.
fn offer_sync() {
    if !io::stderr().is_terminal() {
        debug!("Skipping {CPKG} sync prompt: stderr is not a terminal");
        warn!("{SYNC_HINT}");
        return;
    }

    let confirmed = Confirm::new()
        .with_prompt(
            "Run `my_cpkg sync` now to download dependencies and generate cmake/wtr_modules.cmake?",
        )
        .default(true)
        .interact()
        .unwrap_or(false);

    if !confirmed {
        info!("{CPKG} sync skipped");
        warn!("{SYNC_HINT}");
        return;
    }

    info!("Synchronizing {CPKG} dependencies (network access may be required)");
    let mut command = Command::new(CPKG);
    command.arg("sync");

    match command_status_live(command, "my_cpkg sync") {
        Ok(status) if status.success() => info!("{CPKG} sync finished"),
        Ok(status) => warn!("{CPKG} sync failed with status: {status}; {SYNC_HINT}"),
        Err(error) => warn!("Failed to execute {CPKG} sync: {error}; {SYNC_HINT}"),
    }
}

fn is_available() -> bool {
    let mut command = Command::new(CPKG);
    command.arg("--version");

    command_status(command, "my_cpkg --version").is_ok_and(|status| status.success())
}

fn run_command(command: Command, label: &str) -> anyhow::Result<()> {
    let status =
        command_status(command, label).with_context(|| format!("Failed to execute {label}"))?;

    if status.success() {
        return Ok(());
    }

    Err(anyhow!("{label} failed with status: {status}"))
}
