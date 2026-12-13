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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Bitmap;
    use crate::Offer;
    use crate::hashing::hash_reader;
    use crate::receiver::ReceiverAction;
    use pigeonrs_protocol::MIN_CHUNK_SIZE;
    use std::io::Write;

    /// jeder test bekommt seinen eigenen leeren ordner
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pigeonrs_finish_{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn data() -> Vec<u8> {
        (0..10_000u32).map(|i| (i % 251) as u8).collect()
    }

    fn manifest(data: &[u8]) -> Manifest {
        hash_reader(data, MIN_CHUNK_SIZE).unwrap()
    }

    /// legt die part datei und den manifest cache so an wie nach einer übertragung
    fn prepare(dir: &Path, part_data: &[u8]) {
        fs::write(part_path(dir, "foto.jpg"), part_data).unwrap();
        fs::write(manifest_cache_path(dir, "foto.jpg"), b"cache").unwrap();
    }

    #[test]
    fn fertige_datei_wird_umbenannt() {
        let dir = temp_dir("ok");
        let data = data();
        prepare(&dir, &data);

        let path = finalize_file(&dir, "foto.jpg", &manifest(&data)).unwrap();

        assert_eq!(path, dir.join("foto.jpg"));
        assert_eq!(fs::read(&path).unwrap(), data);
        assert!(!part_path(&dir, "foto.jpg").exists());
        assert!(!manifest_cache_path(&dir, "foto.jpg").exists());
    }

    #[test]
    fn leere_datei_wird_auch_umbenannt() {
        let dir = temp_dir("leer");
        prepare(&dir, b"");

        let path = finalize_file(&dir, "foto.jpg", &manifest(b"")).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"");
    }

    #[test]
    fn kaputte_part_datei_gibt_hash_mismatch() {
        let dir = temp_dir("kaputt");
        let data = data();
        prepare(&dir, &vec![0; data.len()]);

        let err = finalize_file(&dir, "foto.jpg", &manifest(&data)).unwrap_err();

        assert!(matches!(err, CoreError::HashMismatch));
        assert!(part_path(&dir, "foto.jpg").exists());
        assert!(!dir.join("foto.jpg").exists());
    }

    #[test]
    fn vorhandene_datei_wird_nicht_ueberschrieben() {
        let dir = temp_dir("vorhanden");
        let data = data();
        prepare(&dir, &data);
        fs::write(dir.join("foto.jpg"), b"alt").unwrap();

        let err = finalize_file(&dir, "foto.jpg", &manifest(&data)).unwrap_err();

        assert!(matches!(err, CoreError::AlreadyExists { .. }));
        assert_eq!(fs::read(dir.join("foto.jpg")).unwrap(), b"alt");
        assert!(part_path(&dir, "foto.jpg").exists());
    }

    #[test]
    fn ohne_part_datei_gibt_es_einen_fehler() {
        let dir = temp_dir("fehlt");
        let err = finalize_file(&dir, "foto.jpg", &manifest(&data())).unwrap_err();
        assert!(matches!(err, CoreError::Open { .. }));
    }

    #[test]
    fn unsicherer_name_wird_abgelehnt() {
        let dir = temp_dir("name");
        let err = finalize_file(&dir, "../foto.jpg", &manifest(&data())).unwrap_err();
        assert!(matches!(err, CoreError::InvalidFileName { .. }));
    }

    /// empfänger, der schon das offer für `data` angenommen hat
    fn receiving(data: &[u8]) -> ReceiverMachine {
        let offer = Offer::new("foto.jpg", manifest(data)).unwrap();
        let mut machine = ReceiverMachine::new();
        machine.handle(offer.to_message()).unwrap();
        let count = offer.manifest.chunk_count();
        machine.accept(Bitmap::new(count)).unwrap();
        machine
    }

    #[test]
    fn ganzer_empfang_bis_zum_done() {
        let dir = temp_dir("ablauf");
        let data = data();
        let mut machine = receiving(&data);
        let mut part = fs::File::create(part_path(&dir, "foto.jpg")).unwrap();

        // die chunks kommen der reihe nach und werden hinten angehängt
        let size = MIN_CHUNK_SIZE as usize;
        for (index, piece) in data.chunks(size).enumerate() {
            let chunk = Message::Chunk {
                index: index as u32,
                data: piece.to_vec(),
            };
            let ReceiverAction::Write { data, .. } = machine.handle(chunk).unwrap() else {
                panic!("chunk {index} sollte geschrieben werden");
            };
            part.write_all(&data).unwrap();
        }
        drop(part);

        let (path, done) = complete_transfer(&mut machine, &dir).unwrap();

        let manifest_hash = manifest(&data).manifest_hash;
        assert_eq!(done, Message::Done { manifest_hash });
        assert_eq!(fs::read(path).unwrap(), data);
        assert!(machine.is_finished());
    }

    #[test]
    fn fertig_machen_geht_erst_wenn_alles_da_ist() {
        let dir = temp_dir("zu_frueh");
        let mut machine = receiving(&data());

        let err = complete_transfer(&mut machine, &dir).unwrap_err();

        assert!(matches!(err, CoreError::TransferNotComplete));
        assert_eq!(machine.state(), ReceiverState::Receiving);
    }

    #[test]
    fn fehler_beim_fertig_machen_bricht_ab() {
        let dir = temp_dir("abbruch");
        // leere datei, also ist der empfänger sofort fertig, aber die part datei fehlt
        let mut machine = receiving(b"");

        let err = complete_transfer(&mut machine, &dir).unwrap_err();

        assert!(matches!(err, CoreError::Open { .. }));
        assert_eq!(machine.state(), ReceiverState::Failed);
    }
}
