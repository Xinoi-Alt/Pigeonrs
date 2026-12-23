use crate::Bitmap;
use crate::error::{CoreError, Result};
use crate::file_writer::{is_safe_file_name, valid_chunks};
use crate::finish::manifest_cache_path;
use crate::offer::Offer;
use pigeonrs_protocol::Message;
use std::fs;
use std::path::Path;

/// speichert das Manifest aus dem Offer neben der .part-Datei
pub fn save_manifest_cache(target_dir: &Path, offer: &Offer) -> Result<()> {
    let path = manifest_cache_path(target_dir, &offer.file_name);
    let bytes = offer.to_message().to_bytes()?;
    fs::write(&path, bytes).map_err(|source| CoreError::Create { path, source })
}

/// lädt das gespeicherte Offer, None wenn die Datei fehlt oder kaputt ist
pub fn load_manifest_cache(target_dir: &Path, file_name: &str) -> Option<Offer> {
    if !is_safe_file_name(file_name) {
        return None;
    }
    let path = manifest_cache_path(target_dir, file_name);
    let bytes = fs::read(path).ok()?;
    let message = Message::from_bytes(&bytes).ok()?;
    let offer = Offer::from_message(message).ok()?;
    if offer.file_name == file_name {
        Some(offer)
    } else {
        None
    }
}
/// nur wenn der cache dasselbe manifest hat, wird die .part neu gehasht (Protokoll absatz 6)
pub fn resume_bitmap(target_dir: &Path, offer: &Offer) -> Result<Bitmap> {
    let same_manifest = load_manifest_cache(target_dir, &offer.file_name)
        .is_some_and(|alt| alt.manifest.manifest_hash == offer.manifest.manifest_hash);
    if same_manifest {
        valid_chunks(target_dir, &offer.file_name, &offer.manifest)
    } else {
        Ok(Bitmap::new(offer.manifest.chunk_count()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_writer::part_path;
    use crate::hashing::hash_reader;
    use pigeonrs_protocol::MIN_CHUNK_SIZE;

    #[test]
    fn saved_manifest_can_be_loaded_again() {
        // eigener leerer Ordner für den Test
        let dir = std::env::temp_dir().join("pigeonrs_manifest_cache");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let data = vec![7u8; 10_000];
        let manifest = hash_reader(data.as_slice(), MIN_CHUNK_SIZE).unwrap();
        let offer = Offer::new("foto.jpg", manifest).unwrap();

        save_manifest_cache(&dir, &offer).unwrap();
        assert_eq!(load_manifest_cache(&dir, "foto.jpg"), Some(offer));

        // 2. Datei kaputt machen, dann muss None kommen
        fs::write(manifest_cache_path(&dir, "foto.jpg"), b"kaputt").unwrap();
        assert_eq!(load_manifest_cache(&dir, "foto.jpg"), None);
    }

    #[test]
    fn chunks_getting_recognised() {
        let dir = std::env::temp_dir().join("pigeonrs_resume_ok");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let data = vec![7u8; 10_000];
        let manifest = hash_reader(data.as_slice(), MIN_CHUNK_SIZE).unwrap();
        let offer = Offer::new("foto.jpg", manifest).unwrap();

        save_manifest_cache(&dir, &offer).unwrap();
        let mut part = data.clone();
        part[4096..].fill(0);
        fs::write(part_path(&dir, "foto.jpg"), &part).unwrap();

        let have = resume_bitmap(&dir, &offer).unwrap();
        assert!(have.get(0));
        assert!(!have.get(1));
    }

    #[test]
    fn other_manifest_in_cache() {
        let dir = std::env::temp_dir().join("pigeonrs_resume_other");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let data1 = vec![7u8; 10_000];
        let data2 = vec![8u8; 10_000];
        let manifest1 = hash_reader(data1.as_slice(), MIN_CHUNK_SIZE).unwrap();
        let manifest2 = hash_reader(data2.as_slice(), MIN_CHUNK_SIZE).unwrap();
        let offer1 = Offer::new("foto.jpg", manifest1).unwrap();
        let offer2 = Offer::new("foto.jpg", manifest2).unwrap();

        save_manifest_cache(&dir, &offer1).unwrap();
        fs::write(part_path(&dir, "foto.jpg"), &data2).unwrap();

        let have = resume_bitmap(&dir, &offer2).unwrap();

        assert_eq!(have.count_have(), 0);
    }
}
