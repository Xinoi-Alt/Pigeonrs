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
        .filter(|event| matches!(event, TransferEvent::Progress { .. }))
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
