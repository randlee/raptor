//! JSON output and typed errors shared by raptor subcommands.

use serde::Serialize;
use std::{fmt::Display, path::Path};

/// A typed input diagnostic: printed as JSON, exits with status 2.
#[derive(Debug, Serialize)]
pub struct CliError {
    pub code: &'static str,
    pub message: String,
    pub action: String,
}

impl CliError {
    pub fn input(code: &'static str, path: &Path, error: impl Display) -> Self {
        Self {
            code,
            message: format!("{}: {error}", path.display()),
            action: "Fix or supply the named input; nothing was changed.".to_owned(),
        }
    }
}

pub fn print_json(value: &impl Serialize) {
    match serde_json::to_string_pretty(value) {
        Ok(text) => println!("{text}"),
        Err(error) => {
            println!("{{\"error\":{{\"code\":\"SERIALIZATION\",\"message\":\"{error}\"}}}}")
        }
    }
}
