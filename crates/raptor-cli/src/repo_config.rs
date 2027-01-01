//! The repository settings the CLI reads from `.raptor/raptor.toml`.

use raptor_schema::IdDigits;
use serde::Deserialize;
use std::{fs, io::ErrorKind, path::Path};

use crate::output::CliError;

#[derive(Deserialize)]
struct RepoConfig {
    #[serde(default)]
    record_id_digits: IdDigits,
}

/// The repository's `record_id_digits`, or four when `raptor.toml` or the key is absent.
pub fn record_id_digits(root: &Path) -> Result<IdDigits, CliError> {
    let path = root.join(".raptor/raptor.toml");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(IdDigits::default()),
        Err(error) => return Err(CliError::input("CONFIG_UNREADABLE", &path, error)),
    };
    toml::from_str::<RepoConfig>(&text)
        .map(|config| config.record_id_digits)
        .map_err(|error| CliError::input("CONFIG_INVALID", &path, error))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digits_for(config: Option<&str>) -> Result<IdDigits, CliError> {
        let root = tempdir();
        if let Some(text) = config {
            fs::create_dir_all(root.join(".raptor")).unwrap();
            fs::write(root.join(".raptor/raptor.toml"), text).unwrap();
        }
        let result = record_id_digits(&root);
        fs::remove_dir_all(&root).unwrap();
        result
    }

    fn tempdir() -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "raptor-repo-config-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_to_four_without_file_or_key() {
        assert_eq!(digits_for(None).unwrap(), IdDigits::Four);
        assert_eq!(
            digits_for(Some("repository_id = \"urn:x\"\n")).unwrap(),
            IdDigits::Four
        );
    }

    #[test]
    fn reads_three_and_four() {
        assert_eq!(
            digits_for(Some("record_id_digits = 3\n")).unwrap(),
            IdDigits::Three
        );
        assert_eq!(
            digits_for(Some("record_id_digits = 4\n")).unwrap(),
            IdDigits::Four
        );
    }

    #[test]
    fn rejects_other_values_naming_the_allowed_ones() {
        for bad in ["5", "0", "\"3\"", "true", "3.5"] {
            let error = digits_for(Some(&format!("record_id_digits = {bad}\n"))).unwrap_err();
            assert_eq!(error.code, "CONFIG_INVALID", "{bad}");
            assert!(
                error.message.contains("record_id_digits of 3 or 4"),
                "{bad}: {}",
                error.message
            );
        }
    }
}
