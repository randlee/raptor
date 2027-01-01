mod code_tree;
mod engine;
mod freshness;
mod markers;
mod matches;
mod output;
mod pointer_store;
mod repo_config;
mod scan;
mod selection;
mod touch;
mod validate;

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
    /// Validate imported pointers against working-tree code; never writes pointers.
    Validate(ValidateArgs),
    /// Regenerate derived implementation_matches by running queries at a commit.
    Matches(MatchesArgs),
    /// Report, read-only, the hot-path pins a code change touches (touches are data).
    ///
    /// The baseline is the recorded matches of each hot_path pointer. Produce it in
    /// this order: (1) import the repository (scripts/repo_import.py), (2) run
    /// `raptor implements matches` at the verified commit, (3) re-import so the JSON
    /// index carries the matches. `--db` sees matches after step 2; `--index` only
    /// after step 3. The snapshot must be fresh (else SNAPSHOT_STALE). Every
    /// completed comparison exits 0; typed errors exit 2.
    #[command(verbatim_doc_comment)]
    Touch(TouchArgs),
}

#[derive(Args)]
#[command(group(ArgGroup::new("snapshot").required(true).multiple(false)))]
struct TouchArgs {
    /// The records repository whose snapshot freshness is checked first.
    #[arg(long)]
    records_root: PathBuf,
    /// Checkout of the code repository owning the hot-path pointers.
    #[arg(long)]
    repo_root: PathBuf,
    /// The base commit of the change.
    #[arg(long)]
    base: String,
    /// The fixed head commit of the change.
    #[arg(long)]
    head: String,
    /// A Raptor JSON index snapshot.
    #[arg(long, group = "snapshot")]
    index: Option<PathBuf>,
    /// A Raptor SQLite database snapshot.
    #[arg(long, group = "snapshot")]
    db: Option<PathBuf>,
    /// Restrict to hot pointers targeting this record id.
    #[arg(long)]
    record: Option<String>,
}

#[derive(Args)]
struct ValidateArgs {
    /// The Raptor SQLite database holding imported pointers.
    #[arg(long)]
    db: PathBuf,
    /// Checkout of a pointer-owning repository (repeat per repository).
    #[arg(long = "repo-root")]
    repo_roots: Vec<PathBuf>,
    /// Select pointers owned by this repo_id URN.
    #[arg(long)]
    repo: Option<String>,
    /// Select pointers targeting this record id.
    #[arg(long)]
    record: Option<String>,
}

#[derive(Args)]
struct MatchesArgs {
    /// The Raptor SQLite database holding imported pointers.
    #[arg(long)]
    db: PathBuf,
    /// Checkout of the pointer-owning repository.
    #[arg(long = "repo-root")]
    repo_root: PathBuf,
    /// The code commit to query.
    #[arg(long)]
    commit: String,
    /// Restrict regeneration to pointers targeting this record id.
    #[arg(long)]
    record: Option<String>,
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

fn emit<T: serde::Serialize>(
    result: Result<T, output::CliError>,
    failed: impl Fn(&T) -> bool,
) -> ExitCode {
    match result {
        Ok(value) => {
            print_json(&value);
            ExitCode::from(u8::from(failed(&value)))
        }
        Err(error) => {
            print_json(&serde_json::json!({ "error": error }));
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        None => ExitCode::SUCCESS,
        Some(Command::Implements(Implements::Validate(args))) => emit(
            validate::run(
                &args.db,
                &args.repo_roots,
                args.repo.as_deref(),
                args.record.as_deref(),
            ),
            validate::Report::failed,
        ),
        Some(Command::Implements(Implements::Matches(args))) => emit(
            matches::regenerate(
                &args.db,
                &args.repo_root,
                &args.commit,
                args.record.as_deref(),
            ),
            matches::Report::failed,
        ),
        Some(Command::Implements(Implements::Touch(args))) => {
            let snapshot = match (args.index, args.db) {
                (Some(index), _) => Snapshot::Index(index),
                (_, Some(db)) => Snapshot::Db(db),
                (None, None) => unreachable!("clap requires exactly one snapshot"),
            };
            emit(
                touch::run(
                    &args.records_root,
                    &args.repo_root,
                    &snapshot,
                    &args.base,
                    &args.head,
                    args.record.as_deref(),
                ),
                |_| false,
            )
        }
        Some(Command::Implements(Implements::Freshness(args))) => {
            let snapshot = match (args.index, args.db) {
                (Some(index), _) => Snapshot::Index(index),
                (_, Some(db)) => Snapshot::Db(db),
                (None, None) => unreachable!("clap requires exactly one snapshot"),
            };
            emit(freshness::check(&args.records_root, &snapshot), |result| {
                result.state == State::Stale
            })
        }
    }
}
