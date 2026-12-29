//! resume tests: erst bricht der proxy die verbindung nach ein paar bytes ab,
//! dann wird dieselbe datei nochmal direkt geschickt

use super::*;

const RESUME_FILE: &str = "resume.bin";

/// legt die quelldatei an: 2,5 MiB, also 3 chunks (1 MiB, 1 MiB, 0,5 MiB)
fn resume_setup(name: &str) -> (PathBuf, PathBuf, Vec<u8>) {
    let data: Vec<u8> = (0..2_621_440u32).map(|i| (i % 251) as u8).collect();
    let source = temp_dir(&format!("{name}_send")).join(RESUME_FILE);
    fs::write(&source, &data).unwrap();
    (source, temp_dir(&format!("{name}_recv")), data)
}

/// ein versuch über den proxy, der nach `cut` bytes vom sender kappt
fn interrupted_attempt(source: &Path, rec_dir: &Path, cut: u64) {
    let (rec_addr, rec) = spawn_receiver(rec_dir.to_path_buf());
    let proxy = TestProxy::start(rec_addr, vec![Some(cut)]).unwrap();
    let sender = spawn_sender(proxy.addr, source.to_path_buf());

    assert!(sender.join().unwrap().is_err());
    assert!(rec.join().unwrap().is_err());
    assert!(!rec_dir.join(RESUME_FILE).exists());
}

/// ein versuch ohne abbruch, gibt zurück wie viele chunks der sender dabei geschickt hat
fn resumed_attempt(source: &Path, rec_dir: &Path) -> usize {
    let (rec_addr, rec) = spawn_receiver(rec_dir.to_path_buf());
    let (sender, events) = spawn_sender_with_events(rec_addr, source.to_path_buf());

    sender.join().unwrap().unwrap();
    rec.join().unwrap().unwrap();
    // der sender meldet nach jedem geschickten chunk einmal Progress
    events
        .try_iter()
        .filter(|event| matches!(event, Event::Progress { .. }))
        .count()
}

/// am ende muss die datei vollständig da sein und die part datei weg
fn assert_arrived(rec_dir: &Path, data: &[u8]) {
    assert_eq!(fs::read(rec_dir.join(RESUME_FILE)).unwrap(), data);
    assert!(!rec_dir.join(format!("{RESUME_FILE}.part")).exists());
}

/// abbruch mitten im zweiten chunk: chunk 0 ist da, nur chunk 1 und 2 werden nochmal geschickt
#[test]
fn resume_after_cut_in_second_chunk() {
    let (source, rec_dir, data) = resume_setup("resume_mitte");

    interrupted_attempt(&source, &rec_dir, 1_500_000);
    assert_eq!(resumed_attempt(&source, &rec_dir), 2);
    assert_arrived(&rec_dir, &data);
}

/// abbruch schon im hello: es kam noch kein offer an, also gibt es auch keine part datei
#[test]
fn resume_after_cut_in_hello() {
    let (source, rec_dir, data) = resume_setup("resume_hello");

    interrupted_attempt(&source, &rec_dir, 10);
    assert!(!rec_dir.join(format!("{RESUME_FILE}.part")).exists());
    assert_eq!(resumed_attempt(&source, &rec_dir), 3);
    assert_arrived(&rec_dir, &data);
}

/// abbruch direkt nach dem offer: part datei ist angelegt, aber noch kein chunk drin
#[test]
fn resume_after_cut_after_offer() {
    let (source, rec_dir, data) = resume_setup("resume_offer");

    interrupted_attempt(&source, &rec_dir, 1_000);
    assert!(rec_dir.join(format!("{RESUME_FILE}.part")).exists());
    assert_eq!(resumed_attempt(&source, &rec_dir), 3);
    assert_arrived(&rec_dir, &data);
}

/// abbruch im letzten chunk: nur der letzte chunk wird nochmal geschickt
#[test]
fn resume_after_cut_in_last_chunk() {
    let (source, rec_dir, data) = resume_setup("resume_ende");

    interrupted_attempt(&source, &rec_dir, 2_200_000);
    assert_eq!(resumed_attempt(&source, &rec_dir), 1);
    assert_arrived(&rec_dir, &data);
}

/// zweimal hintereinander abgebrochen: jeder versuch macht da weiter, wo der letzte aufgehört hat
#[test]
fn resume_after_two_cuts_in_a_row() {
    let (source, rec_dir, data) = resume_setup("resume_zweimal");

    // erster versuch: chunk 0 kommt an
    interrupted_attempt(&source, &rec_dir, 1_500_000);
    // zweiter versuch: hello, offer und chunk 1 kommen an, chunk 2 nicht mehr
    interrupted_attempt(&source, &rec_dir, 1_200_000);
    assert_eq!(resumed_attempt(&source, &rec_dir), 1);
    assert_arrived(&rec_dir, &data);
}

/// quelldatei zwischen zwei versuchen geändert: cache passt nicht mehr,
/// also wird die ganze datei neu geschickt
#[test]
fn resume_after_source_changed_between_attempts() {
    let (source, rec_dir, mut data) = resume_setup("resume_geaendert");

    // chunk 0 und 1 kommen an
    interrupted_attempt(&source, &rec_dir, 2_200_000);

    // jetzt ändert sich ein byte in chunk 0
    data[10] ^= 0xff;
    fs::write(&source, &data).unwrap();

    // anderes manifest als im cache → neue übertragung, alle 3 chunks kommen neu (Protokoll absatz 6)
    assert_eq!(resumed_attempt(&source, &rec_dir), 3);
    assert_arrived(&rec_dir, &data);
}

/// Durchsatz zählt nur, was wirklich geschickt wurde: nach Abbruch im zweiten Chunk nur Chunk 1 und 2.
#[test]
fn throughput_counts_only_resent_chunks() {
    let (source, rec_dir, data) = resume_setup("resume_durchsatz");
    interrupted_attempt(&source, &rec_dir, 1_500_000);

    let (rec_addr, rec) = spawn_receiver(rec_dir);
    let (sender, events) = spawn_sender_with_events(rec_addr, source);
    sender.join().unwrap().unwrap();
    rec.join().unwrap().unwrap();

    // Finished-Event des Senders heraussuchen.
    let throughput = events
        .try_iter()
        .find_map(|event| match event {
            Event::Finished { throughput, .. } => Some(throughput),
            _ => None,
        })
        .unwrap();

    // 2,5 MiB Datei minus Chunk 0 (1 MiB), der schon in der part datei lag.
    assert_eq!(throughput.bytes, (data.len() - 1024 * 1024) as u64);
}
