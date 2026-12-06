use crate::error::{CoreError, Result};
use crate::hashing::compute_manifest_hash;
use pigeonrs_protocol::{MAX_CHUNK_SIZE, MAX_FILE_SIZE, MIN_CHUNK_SIZE, Message};

/// Manifest einer Datei
/// Felder zum Lesen frei, gebaut mit Manifest::from_chunk_hashes
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub file_size: u64,
    pub chunk_size: u32,
    pub chunk_hashes: Vec<[u8; 32]>,
    pub manifest_hash: [u8; 32],
}

impl Manifest {
    /// baut Manifest aus Chunks mit Funktin aus hashes.rs
    pub fn from_chunk_hashes(
        file_size: u64,
        chunk_size: u32,
        chunk_hashes: Vec<[u8; 32]>,
    ) -> Result<Self> {
        let manifest_hash = compute_manifest_hash(&chunk_hashes);
        Self::from_parts(file_size, chunk_size, chunk_hashes, manifest_hash)
    }

    /// baut Manifest aus fertiges Werten (z.b. Offer) und prüft:
    /// Dateigröße, ChunkGröße, Chunkhashes und ManifestHash
    pub fn from_parts(
        file_size: u64,
        chunk_size: u32,
        chunk_hashes: Vec<[u8; 32]>,
        manifest_hash: [u8; 32],
    ) -> Result<Self> {
        if file_size > MAX_FILE_SIZE {
            return Err(CoreError::FileTooLarge { size: file_size });
        }
        if !(MIN_CHUNK_SIZE..=MAX_CHUNK_SIZE).contains(&chunk_size) {
            return Err(CoreError::InvalidChunkSize(chunk_size));
        }
        let expected = file_size.div_ceil(u64::from(chunk_size));
        if chunk_hashes.len() as u64 != expected {
            return Err(CoreError::ChunkCountMissmatch {
                expected,
                found: chunk_hashes.len(),
            });
        }
        if manifest_hash != compute_manifest_hash(&chunk_hashes) {
            return Err(CoreError::ManifestHashMissmatch);
        }

        Ok(Self {
            file_size,
            chunk_size,
            chunk_hashes,
            manifest_hash,
        })
    }

    /// Anzahl der Chunks (bei einer leeren Datei 0)
    pub fn chunk_count(&self) -> usize {
        self.chunk_hashes.len()
    }

    /// Länge von chunk mit 'index' in Byte
    pub fn chunk_len(&self, index: usize) -> Option<usize> {
        let start = (index as u64).saturating_mul(u64::from(self.chunk_size));
        if index >= self.chunk_count() || start >= self.file_size {
            return None;
        }
        Some((self.file_size - start).min(u64::from(self.chunk_size)) as usize)
    }

    /// erstelt Offer Nachricht für Empfänger aus Manifest
    pub fn to_offer(&self, file_name: &str) -> Message {
        Message::Offer {
            file_name: file_name.to_string(),
            file_size: self.file_size,
            chunk_size: self.chunk_size,
            chunk_hashes: self.chunk_hashes.clone(),
            manifest_hash: self.manifest_hash,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pigeonrs_protocol::CHUNK_SIZE;

    const MIB: u64 = 1024 * 1024;

    #[test]
    fn falscher_manifest_hash_wird_abgelehnt() {
        let hashes = vec![[1; 32]];
        let err = Manifest::from_parts(10, CHUNK_SIZE, hashes, [0; 32]).unwrap_err();
        assert!(matches!(err, CoreError::ManifestHashMissmatch));
    }

    #[test]
    fn falsche_anzahl_chunk_hashes_wird_abgelehnt() {
        // 2,5 MiB brauchen 3 Chunks
        for count in [0, 2, 4] {
            let hashes = vec![[1; 32]; count];
            let hash = compute_manifest_hash(&hashes);
            let err =
                Manifest::from_parts(2 * MIB + MIB / 2, CHUNK_SIZE, hashes, hash).unwrap_err();
            assert!(
                matches!(err, CoreError::ChunkCountMissmatch { expected: 3, found } if found == count),
                "count={count}: {err:?}"
            );
        }
    }

    #[test]
    fn chunk_len_nur_der_letzte_chunk_ist_kuerzer() {
        let size = 2 * MIB + MIB / 2;
        let manifest = Manifest::from_chunk_hashes(size, CHUNK_SIZE, vec![[7; 32]; 3]).unwrap();

        assert_eq!(manifest.chunk_len(0), Some(MIB as usize));
        assert_eq!(manifest.chunk_len(1), Some(MIB as usize));
        assert_eq!(manifest.chunk_len(2), Some((MIB / 2) as usize));
        assert_eq!(manifest.chunk_len(3), None);
    }
}
