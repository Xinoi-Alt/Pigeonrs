use crate::error::{CoreError, Result};
use crate::hashing::hash_file;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;

//Legt die Datei im Zielordner an, join klebt Ordner und Dateinamen zusammen
// bei zwei Verbindungen mit demselben Dateinamen gewinnt nur eine
pub fn create_file(target_dir: &Path, file_name: &str) -> Result<File> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hashing::{compute_manifest_hash, hash_chunk};

    //Datei schreiben, danach passt der richtige Hash und ein falscher nicht
    #[test]
    fn written_file_is_verified() {
        let dir = std::env::temp_dir();
        let mut file = create_file(&dir, "pigeonrs_test.txt").unwrap();
        write_block(&mut file, b"hallo").unwrap();

        let hash = compute_manifest_hash(&[hash_chunk(b"hallo")]);
        assert!(verify_file(&dir, "pigeonrs_test.txt", hash).is_ok());
        assert!(verify_file(&dir, "pigeonrs_test.txt", [0u8; 32]).is_err());
    }
}
