use crate::error::{CoreError, Result};
use crate::file_writer::is_safe_file_name;
use crate::hashing::hash_file_with_chunk_size;
use crate::manifest::Manifest;
use crate::receiver::{ReceiverMachine, ReceiverState};
use pigeonrs_protocol::Message;
use std::fs;
use std::path::{Path, PathBuf};

/// in diese datei kommen die chunks während der übertragung
pub fn part_path(target_dir: &Path, file_name: &str) -> PathBuf {
    target_dir.join(format!("{file_name}.part"))
}

/// hier liegt das manifest, damit man später weitermachen kann
pub fn manifest_cache_path(target_dir: &Path, file_name: &str) -> PathBuf {
    target_dir.join(format!("{file_name}.pigeonrs"))
}

/// prüft die part datei gegen das manifest und gibt ihr dann den richtigen namen
pub fn finalize_file(target_dir: &Path, file_name: &str, manifest: &Manifest) -> Result<PathBuf> {
    if !is_safe_file_name(file_name) {
        return Err(CoreError::InvalidFileName {
            name: file_name.to_string(),
        });
    }

    let part = part_path(target_dir, file_name);
    let actual = hash_file_with_chunk_size(&part, manifest.chunk_size)?;
    if &actual != manifest {
        // die part datei bleibt liegen, beim nächsten versuch wird sie eh neu geprüft
        return Err(CoreError::HashMismatch);
    }

    // rename würde eine vorhandene datei einfach überschreiben
    let path = target_dir.join(file_name);
    if path.exists() {
        return Err(CoreError::AlreadyExists { path });
    }
    fs::rename(&part, &path).map_err(|source| CoreError::Rename {
        from: part.clone(),
        to: path.clone(),
        source,
    })?;

    // klappt das löschen nicht ist das egal, die datei selbst ist ja fertig
    let _ = fs::remove_file(manifest_cache_path(target_dir, file_name));
    Ok(path)
}

/// alle chunks sind da: datei fertig machen und das done für den sender holen
pub fn complete_transfer(
    machine: &mut ReceiverMachine,
    target_dir: &Path,
) -> Result<(PathBuf, Message)> {
    if machine.state() != ReceiverState::Finishing {
        return Err(CoreError::TransferNotComplete);
    }
    let Some(offer) = machine.offer().cloned() else {
        return Err(CoreError::TransferNotComplete);
    };

    match finalize_file(target_dir, &offer.file_name, &offer.manifest) {
        Ok(path) => {
            let done = machine.finish().ok_or(CoreError::TransferNotComplete)?;
            Ok((path, done))
        }
        Err(err) => {
            machine.abort();
            Err(err)
        }
    }
}
