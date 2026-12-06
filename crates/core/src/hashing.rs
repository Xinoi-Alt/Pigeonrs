use crate::error::{CoreError, Result};
use crate::manifest::Manifest;
use pigeonrs_protocol::{CHUNK_SIZE, MAX_CHUNK_SIZE, MIN_CHUNK_SIZE};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

/// File-Path öffnen und Hashing anstoßen -> sollte von Sender ausgeführt werden
pub fn hash_file(path: &Path) -> Result<Manifest> {
    hash_file_with_chunk_size(path, CHUNK_SIZE)
}

/// Wie hash_file aber mit bestimmter Chunk-Größe
///Empfänge braucht das um Offer zu prüfen
pub fn hash_file_with_chunk_size(path: &Path, chunk_size: u32) -> Result<Manifest> {
    let file = File::open(path).map_err(|source| CoreError::Open {
        path: path.to_path_buf(),
        source,
    })?;

    hash_reader(file, chunk_size)
}

/// Liest eine Datei chunkweise und liefert am Ende FileDigest
//R: Read bedeuted alles was den Trait Read implementiert
pub fn hash_reader<R: Read>(mut r: R, chunk_size: u32) -> Result<Manifest> {
    //check ob chunk_size zwischen MIN_CHUNK_SIZE und MAX_CHUNK_SIZE liegt (..= -> von bis einschließlich), wenn nicht dann Err
    if !(MIN_CHUNK_SIZE..=MAX_CHUNK_SIZE).contains(&chunk_size) {
        return Err(CoreError::InvalidChunkSize(chunk_size));
    }

    let chunk_len = chunk_size as usize;
    let mut chunk_hashes = Vec::new();
    let mut file_size = 0u64;

    loop {
        let chunk = read_chunk(&mut r, chunk_len)?;
        if chunk.is_empty() {
            break;
        }
        chunk_hashes.push(hash_chunk(&chunk));
        file_size += chunk.len() as u64;
        if chunk.len() < chunk_len {
            break;
        }
    }

    Manifest::from_chunk_hashes(file_size, chunk_size, chunk_hashes)
}

/// liest die Datei liefert einen Chunk davon
fn read_chunk<R: Read>(r: &mut R, chunk_size: usize) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; chunk_size];
    let mut filled = 0;
    // da read() nicht immer chunk_size liefert, muss es öfter für einen Chunk ausgeführt werden
    while filled < chunk_size {
        match r.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    buf.truncate(filled);
    Ok(buf)
}

/// generiere Hash für alle Chunks zusammen
pub fn compute_manifest_hash(chunk_hashes: &[[u8; 32]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for hash in chunk_hashes {
        hasher.update(hash);
    }
    *hasher.finalize().as_bytes()
}

/// generiere Blake3 Hash für Eingabe-bytes
pub fn hash_chunk(data: &[u8]) -> [u8; 32] {
    *blake3::hash(data).as_bytes()
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
