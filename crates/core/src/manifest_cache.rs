use crate::error::{CoreError, Result};
use crate::finish::manifest_cache_path;
use crate::offer::Offer;
use std::fs;
use std::path::Path;

/// speichert das Manifest aus dem Offer neben der .part-Datei
pub fn save_manifest_cache(target_dir: &Path, offer: &Offer) -> Result<()> {
    let path = manifest_cache_path(target_dir, &offer.file_name);
    let bytes = offer.to_message().to_bytes()?;
    fs::write(&path, bytes).map_err(|source| CoreError::Create { path, source })
}
