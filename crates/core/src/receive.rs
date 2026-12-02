use crate::error::{CoreError, Result};
use crate::hashing::hash_file;
use std::fs::File;
use std::io::Write;
use std::path::Path;

//Legt die Datei im Zielordner an, join klebt Ordner und Dateinamen zusammen
pub fn create_file(target_dir: &Path, file_name: &str) -> Result<File> {
    let path = target_dir.join(file_name);
    let file = match File::create(&path) {
        Ok(file) => file,
        Err(source) => return Err(CoreError::Create { path, source }),
    };
    Ok(file)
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
