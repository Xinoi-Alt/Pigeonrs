use crate::error::{CoreError, Result};
use crate::hashing::{hash_file, hash_file_with_chunk_size};
use crate::manifest::Manifest;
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

///Prüft die fertige Datei gegen das Manifest aus dem Offer
pub fn verify_manifest(target_dir: &Path, file_name: &str, manifest: &Manifest) -> Result<()> {
    let path = target_dir.join(file_name);
    let actual = hash_file_with_chunk_size(&path, manifest.chunk_size)?;

    if &actual != manifest {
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
