mod boards;
mod cli;
mod commands;
mod configs;
mod cpkg;
mod creators;
mod gitignore;
mod initializers;
mod patches;
mod render;
mod stm32cubemx;
mod templates;
mod update;
mod update_check;
mod utils;

use crate::cli::Cli;
use clap::Parser;
use clap::error::ErrorKind;
use std::io::{self, IsTerminal, Write};
use tracing::{Level, debug};

fn main() -> anyhow::Result<()> {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        // Released updaters and installers capture stdout and expect the bare tag last.
        Err(err) if err.kind() == ErrorKind::DisplayVersion && io::stdout().is_terminal() => {
            writeln!(
                io::stdout().lock(),
                "{} {} (wleaf666)",
                cli::COMMAND_NAME,
                update::CURRENT_TAG
            )?;
            return Ok(());
        }
        Err(err) => err.exit(),
    };
    init_tracing(cli.verbose);
    debug!(?cli, "Parsed CLI arguments");

    if !cli.no_update_check && !matches!(&cli.command, cli::Commands::Update(_)) {
        update_check::before_command()?;
    }
    commands::run(cli.command)
}

fn init_tracing(verbose: bool) {
    let max_level = if verbose { Level::DEBUG } else { Level::INFO };

    tracing_subscriber::fmt().with_max_level(max_level).init();
}
