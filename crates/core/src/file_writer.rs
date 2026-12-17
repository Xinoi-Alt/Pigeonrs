use crate::Bitmap;
use crate::error::{CoreError, Result};
use crate::hashing::hash_file_with_chunk_size;
use crate::manifest::Manifest;
use pigeonrs_protocol::MAX_FILE_NAME_LEN;
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

///Prüft die fertig empfangene .part-Datei gegen das Manifest aus dem Offer
pub fn verify_manifest(target_dir: &Path, file_name: &str, manifest: &Manifest) -> Result<()> {
    let path = part_path(target_dir, file_name);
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

/// öffnet .part-datei wenn vorhanden oder legt neu an. Andert sie auf Zielgröße um
pub fn open_part_file(target_dir: &Path, file_name: &str, file_size: u64) -> Result<File> {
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
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|source| CoreError::Create {
            path: path.clone(),
            source,
        })?;

    // Bei veränderter Größe neu setzen
    let len = file
        .metadata()
        .map_err(|source| CoreError::Create {
            path: path.clone(),
            source,
        })?
        .len();
    if len != file_size {
        file.set_len(file_size)
            .map_err(|source| CoreError::Create { path, source })?;
    }
    Ok(file)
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

/// Checkt welche Chunks in der .part schon korrekt sind. Hasht dafür neu und vergleicht.
/// Gibt Bitmap zurück, die die vorhandenen und fehlenden Chunks repräsentiert
pub fn valid_chunks(target_dir: &Path, file_name: &str, manifest: &Manifest) -> Result<Bitmap> {
    let file_hashed_new =
        hash_file_with_chunk_size(&part_path(target_dir, file_name), manifest.chunk_size)?;
    let mut bitmap = Bitmap::new(manifest.chunk_count());
    // zippt Chunk_hashes von vorhandenen und neu gehashten Chunks zusammen (a, e). Enumerate gibt Index dazu
    for (index, (a, e)) in file_hashed_new
        .chunk_hashes
        .iter()
        .zip(&manifest.chunk_hashes)
        .enumerate()
    {
        if a == e {
            // setzt index auf 1 in Bitmap
            bitmap.set(index)?;
        }
    }
    Ok(bitmap)
}
