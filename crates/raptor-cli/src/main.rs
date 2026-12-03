mod freshness;
mod output;
mod selection;

use clap::{ArgGroup, Args, Parser, Subcommand};
use std::{path::PathBuf, process::ExitCode};

use freshness::{Snapshot, State};
use output::print_json;

#[derive(Parser)]
#[command(
    name = "raptor",
    version,
    about = "Requirements, architecture, plan, test, observability and reporting system for AI agent access"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Implementation-pointer operations.
    #[command(subcommand)]
    Implements(Implements),
}

#[derive(Subcommand)]
enum Implements {
    /// Report, read-only, whether a snapshot matches the records repository's sources and HEAD.
    Freshness(FreshnessArgs),
}

#[derive(Args)]
#[command(group(ArgGroup::new("snapshot").required(true).multiple(false)))]
struct FreshnessArgs {
    /// The records repository whose source selection and HEAD are checked.
    #[arg(long)]
    records_root: PathBuf,
    /// A Raptor JSON index snapshot.
    #[arg(long, group = "snapshot")]
    index: Option<PathBuf>,
    /// A Raptor SQLite database snapshot.
    #[arg(long, group = "snapshot")]
    db: Option<PathBuf>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        None => ExitCode::SUCCESS,
        Some(Command::Implements(Implements::Freshness(args))) => {
            let snapshot = match (args.index, args.db) {
                (Some(index), _) => Snapshot::Index(index),
                (_, Some(db)) => Snapshot::Db(db),
                (None, None) => unreachable!("clap requires exactly one snapshot"),
            };
            match freshness::check(&args.records_root, &snapshot) {
                Ok(result) => {
                    print_json(&result);
                    ExitCode::from(u8::from(result.state == State::Stale))
                }
                Err(error) => {
                    print_json(&serde_json::json!({ "error": error }));
                    ExitCode::from(2)
                }
            }
        }
    }
}
