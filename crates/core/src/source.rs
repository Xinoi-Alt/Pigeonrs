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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hashing::hash_reader;
    use pigeonrs_protocol::MIN_CHUNK_SIZE;
    use std::io::Cursor;

    /// drei chunks, der letzte ist kürzer
    fn data() -> Vec<u8> {
        (0..MIN_CHUNK_SIZE * 2 + 10).map(|i| i as u8).collect()
    }

    fn manifest() -> Manifest {
        hash_reader(data().as_slice(), MIN_CHUNK_SIZE).unwrap()
    }

    #[test]
    fn unveraenderte_datei_gibt_die_richtigen_chunks() {
        let manifest = manifest();
        let mut file = Cursor::new(data());
        let size = MIN_CHUNK_SIZE as usize;

        // absichtlich rückwärts, wie bei einem nack
        let last = read_source_chunk(&mut file, &manifest, 2).unwrap();
        assert_eq!(last, data()[size * 2..]);
        let first = read_source_chunk(&mut file, &manifest, 0).unwrap();
        assert_eq!(first, data()[..size]);
    }

    #[test]
    fn geaenderter_inhalt_gibt_source_changed() {
        let manifest = manifest();
        let mut changed = data();
        changed[MIN_CHUNK_SIZE as usize + 5] ^= 0xff;
        let mut file = Cursor::new(changed);

        // chunk 0 ist noch gleich, chunk 1 nicht mehr
        assert!(read_source_chunk(&mut file, &manifest, 0).is_ok());
        assert!(matches!(
            read_source_chunk(&mut file, &manifest, 1),
            Err(CoreError::SourceChanged)
        ));
    }

    #[test]
    fn kuerzere_datei_gibt_source_changed() {
        let manifest = manifest();
        let mut short = data();
        short.truncate(MIN_CHUNK_SIZE as usize * 2);
        let mut file = Cursor::new(short);

        assert!(matches!(
            read_source_chunk(&mut file, &manifest, 2),
            Err(CoreError::SourceChanged)
        ));
    }

    #[test]
    fn unbekannter_index_ist_ein_fehler() {
        let manifest = manifest();
        let mut file = Cursor::new(data());

        assert!(matches!(
            read_source_chunk(&mut file, &manifest, 3),
            Err(CoreError::ChunkIndexOutOfRange { index: 3, count: 3 })
        ));
    }
}
