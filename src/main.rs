mod config;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about = "Markdown & git driven project management")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize a project-management root in the current directory
    /// (or in a subdirectory with --root)
    Init {
        /// Create the project-management root in a subdirectory <NAME>
        /// and record it in .ageleia-pm.json
        #[arg(long, value_name = "NAME")]
        root: Option<String>,
        /// Digit width of task directory numbers (default 4)
        #[arg(long, value_name = "N")]
        number_pad: Option<usize>,
    },
    /// Refresh the copied SKILL.md and/or the pre-commit hook(s)
    Update {
        /// Only rebuild the pre-commit hook(s)
        #[arg(long)]
        hooks: bool,
        /// Only re-copy the embedded SKILL.md
        #[arg(long)]
        skill: bool,
    },
    /// Validate task format and directory structure (used by the pre-commit hook)
    Validate,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(e) => {
            eprintln!("cannot determine current directory: {e}");
            return ExitCode::FAILURE;
        }
    };
    // Resolving the config here surfaces problems early; commands that create
    // the config (init) simply fall back to defaults when none exists yet.
    let _config = match config::load(&cwd) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    match cli.command {
        Commands::Init { root: _root, number_pad: _pad } => not_implemented("init"),
        Commands::Update { .. } => not_implemented("update"),
        Commands::Validate => not_implemented("validate"),
    }
}

fn not_implemented(command: &str) -> ExitCode {
    eprintln!("ageleia-pm {command} is not implemented yet");
    ExitCode::FAILURE
}