use crate::error::{CoreError, Result};
use crate::hashing::hash_chunk;
use crate::manifest::Manifest;
use std::io::{ErrorKind, Read, Seek, SeekFrom};

/// liest einen chunk aus der quelldatei und prüft ihn gegen das manifest
/// hat sich die datei seit dem hashen geändert, gibt es SourceChanged statt falscher daten
pub fn read_source_chunk<R: Read + Seek>(
    file: &mut R,
    manifest: &Manifest,
    index: usize,
) -> Result<Vec<u8>> {
    let len = manifest
        .chunk_len(index)
        .ok_or(CoreError::ChunkIndexOutOfRange {
            index,
            count: manifest.chunk_count(),
        })?;

    file.seek(SeekFrom::Start(
        index as u64 * u64::from(manifest.chunk_size),
    ))?;
    let mut data = vec![0u8; len];
    match file.read_exact(&mut data) {
        Ok(()) => {}
        // datei ist kürzer geworden
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Err(CoreError::SourceChanged),
        Err(e) => return Err(e.into()),
    }

    // inhalt ist anders als beim hashen
    if hash_chunk(&data) != manifest.chunk_hashes[index] {
        return Err(CoreError::SourceChanged);
    }
    Ok(data)
}
