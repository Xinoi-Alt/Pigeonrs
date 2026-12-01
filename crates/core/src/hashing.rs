use crate::error::{CoreError, Result};
use pigeonrs_protocol::{CHUNK_SIZE, MAX_CHUNK_SIZE, MIN_CHUNK_SIZE};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

/// File Digest speichert Infos über Datei und die Chunk-Hashes
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDigest {
    pub file_size: u64,
    pub chunk_size: u32,
    pub chunk_hashes: Vec<[u8; 32]>,
    pub manifest_hash: [u8; 32],
}

/// File-Path öffnen und Hashing anstoßen -> sollte von Sender ausgeführt werden
pub fn hash_file(path: &Path) -> Result<FileDigest> {
    let file = File::open(path).map_err(|source| CoreError::Open {
        path: path.to_path_buf(),
        source,
    })?;

    hash_reader(file, CHUNK_SIZE)
}

/// Liest eine Datei chunkweise und liefert am Ende FileDigest
//R: Read bedeuted alles was den Trait Read implementiert
pub fn hash_reader<R: Read>(mut r: R, chunk_size: u32) -> Result<FileDigest> {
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

    let manifest_hash = compute_manifest_hash(&chunk_hashes);

    Ok(FileDigest {
        file_size,
        chunk_size: chunk_size as u32,
        chunk_hashes,
        manifest_hash,
    })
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
