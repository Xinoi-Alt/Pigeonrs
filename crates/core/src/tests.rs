use super::*;
use crate::file_writer::{
    create_file, create_part_file, is_safe_file_name, verify_manifest, write_chunk,
};
use std::io::Cursor;
use std::path::PathBuf;

fn test_data(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

struct ShortReader<R> {
    inner: R,
    max: usize,
}
impl<R: Read> Read for ShortReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = buf.len().min(self.max);
        self.inner.read(&mut buf[..n])
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pigeonrs_test_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn written_file_is_verified() {
    let dir = temp_dir("written_file");

    let manifest = hash_reader(Cursor::new(b"hallo"), MIN_CHUNK_SIZE).unwrap();
    let mut file = create_part_file(&dir, "pigeonrs_test.txt", 5).unwrap();
    write_chunk(&mut file, 0, manifest.chunk_size, b"hallo").unwrap();
    assert!(verify_manifest(&dir, "pigeonrs_test.txt", &manifest).is_ok());

    let mut falsch = manifest.clone();
    falsch.manifest_hash = [0; 32];
    assert!(verify_manifest(&dir, "pigeonrs_test.txt", &falsch).is_err());
}

fn assert_digest_correct(len: usize, chunk_size: u32) {
    let data = test_data(len);
    let digest = hash_reader(Cursor::new(&data), chunk_size).unwrap();

    let expected_hashes: Vec<[u8; 32]> = data
        .chunks(chunk_size as usize)
        .map(|c| *blake3::hash(c).as_bytes())
        .collect();
    let expected_manifest = *blake3::hash(&expected_hashes.concat()).as_bytes();

    assert_eq!(digest.file_size, len as u64, "file_size bei len={len}");
    assert_eq!(digest.chunk_hashes, expected_hashes, "Hashes bei len={len}");
    assert_eq!(
        digest.manifest_hash, expected_manifest,
        "Manifest bei len={len}"
    );
}

#[test]
fn hashes_stimmen_auch_an_den_chunk_grenzen() {
    let cs = MIN_CHUNK_SIZE as usize;
    for len in [0, 1, cs - 1, cs, cs + 1, 2 * cs, 2 * cs + cs / 2] {
        assert_digest_correct(len, MIN_CHUNK_SIZE);
    }
}

#[test]
fn short_reads_aendern_das_ergebnis_nicht() {
    let data = test_data(3 * MIN_CHUNK_SIZE as usize + 123);
    let normal = hash_reader(Cursor::new(&data), MIN_CHUNK_SIZE).unwrap();
    for max in [1, 7] {
        let reader = ShortReader {
            inner: Cursor::new(&data),
            max,
        };
        assert_eq!(hash_reader(reader, MIN_CHUNK_SIZE).unwrap(), normal);
    }
}

#[test]
fn ungueltige_chunk_groessen_werden_abgelehnt() {
    for bad in [0, MIN_CHUNK_SIZE - 1, MAX_CHUNK_SIZE + 1] {
        let err = hash_reader(io::empty(), bad).unwrap_err();
        assert!(matches!(err, CoreError::InvalidChunkSize(s) if s == bad));
    }
}

#[test]
fn fehlende_datei_nennt_den_pfad() {
    let err = hash_file(Path::new("gibt-es-nicht.bin")).unwrap_err();
    assert!(matches!(err, CoreError::Open { .. }));
    assert!(err.to_string().contains("gibt-es-nicht.bin"));
}

// race condition checken
#[test]
fn create_file_refuses_existing_file() {
    let dir = std::env::temp_dir().join("pigeonrs_test_create_new");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    create_file(&dir, "a.txt").unwrap();
    assert!(matches!(
        create_file(&dir, "a.txt"),
        Err(CoreError::AlreadyExists { .. })
    ));
}

#[test]
fn unsafe_file_names_are_rejected() {
    assert!(is_safe_file_name("foto.jpg"));
    assert!(is_safe_file_name("Urlaub 2026 (final).pdf"));

    for name in [
        "",
        ".",
        "..",
        "../x",
        "a/b",
        "a\\b",
        "x\0y",
        "x\ny",
        &"a".repeat(256),
    ] {
        assert!(
            !is_safe_file_name(name),
            "{name:?} hätte abgelehnt werden müssen"
        );
    }
}

// create_file legt bei unsicheren namen nichts an
#[test]
fn create_file_refuses_unsafe_name() {
    let dir = temp_dir("unsafe_name");
    assert!(matches!(
        create_file(&dir, "../x"),
        Err(CoreError::InvalidFileName { .. })
    ));
}
