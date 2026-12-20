use crate::error::{CoreError, Result};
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

#[cfg(test)]
mod tests {
    use super::*;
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
}
