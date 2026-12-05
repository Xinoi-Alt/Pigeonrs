use crate::error::{CoreError, Result};
use crate::hashing::hash_file;
use pigeonrs_protocol::MAX_FILE_NAME_LEN;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;

//Legt die Datei im Zielordner an, join klebt Ordner und Dateinamen zusammen
// bei zwei Verbindungen mit demselben Dateinamen gewinnt nur eine
pub fn create_file(target_dir: &Path, file_name: &str) -> Result<File> {
    if !is_safe_file_name(file_name) {
        return Err(CoreError::InvalidFileName {
            name: file_name.to_string(),
        });
    }

    let path = target_dir.join(file_name);

    // atomares prüfen und anlegen der Datei vom Betriebssystem
    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(file) => Ok(file),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Err(CoreError::AlreadyExists { path }),
        Err(source) => Err(CoreError::Create { path, source }),
    }
}

//Schreibt einen Block hinten an die Datei
pub fn write_block(file: &mut File, block: &[u8]) -> Result<()> {
    match file.write_all(block) {
        Ok(()) => Ok(()),
        Err(source) => Err(CoreError::Write { source }),
    }
}

//Vergleicht den Hash der Datei mit dem vom Sender, hash_file rechnet manifest_hash aus
pub fn verify_file(target_dir: &Path, file_name: &str, expected_hash: [u8; 32]) -> Result<()> {
    let path = target_dir.join(file_name);
    let digest = hash_file(&path)?;

    if digest.manifest_hash != expected_hash {
        return Err(CoreError::HashMismatch);
    }

    Ok(())
}

/// nur ein normaler dateiname ist erlaubt: keine ordner, kein `..`, nicht leer, max 255 byte.
/// sonst könnte der sender irgendwo außerhalb vom zielordner was hinschreiben
pub fn is_safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_FILE_NAME_LEN
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', '\0'])
}
