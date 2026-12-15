use crate::error::{CoreError, Result};
use crate::hashing::hash_file_with_chunk_size;
use crate::manifest::Manifest;
use pigeonrs_protocol::MAX_FILE_NAME_LEN;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path,PathBuf};
use std::io::{ErrorKind, Seek, SeekFrom, Write};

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

///Prüft die fertige Datei gegen das Manifest aus dem Offer
pub fn verify_manifest(target_dir: &Path, file_name: &str, manifest: &Manifest) -> Result<()> {
    let path = target_dir.join(file_name);
    let actual = hash_file_with_chunk_size(&path, manifest.chunk_size)?;

    if &actual != manifest {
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
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

/// hängt ".part" an Dateinamen
pub fn part_path(target_dir: &Path, file_name: &str) -> PathBuf {
    target_dir.join(format!("{file_name}.part"))
}

/// legt .part-datei an und ändert sie auf zielgröße um 
pub fn create_part_file(target_dir: &Path, file_name: &str, file_size: u64) -> Result<File> {
    if !is_safe_file_name(file_name) {
        return Err(CoreError::InvalidFileName {
            name: file_name.to_string(),
        });
    }

    let final_path = target_dir.join(file_name);
    if final_path.exists() {
        return Err(CoreError::AlreadyExists { path: final_path });
    }

    let path = part_path(target_dir, file_name);

    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(file) => match file.set_len(file_size) {
            Ok(()) => Ok(file),
            Err(source) => Err(CoreError::Create { path, source }),
        },
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Err(CoreError::AlreadyExists { path }),
        Err(source) => Err(CoreError::Create { path, source }),
    }
}

/// schreibt einen chunk an seine stelle in der datei
pub fn write_chunk(file: &mut File, index: usize, chunk_size: u32, data: &[u8]) -> Result<()> {
    let offset = index as u64 * u64::from(chunk_size);
    file.seek(SeekFrom::Start(offset))
        .map_err(|source| CoreError::Write { source })?;
    file.write_all(data)
        .map_err(|source| CoreError::Write { source })?;
    Ok(())
}



