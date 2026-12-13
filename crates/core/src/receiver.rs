use crate::error::{CoreError, Result};
use crate::hashing::hash_chunk;
use crate::{Bitmap, offer::Offer};
use pigeonrs_protocol::{MAX_CHUNK_RETRIES, Message, RejectReason};

/// die zustände vom empfänger. das hello davor macht schon der handshake
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiverState {
    WaitingForOffer,
    /// offer ist gültig, jetzt wird draußen entschieden
    Deciding,
    Receiving,
    /// alle chunks sind da, die datei wird draußen fertig gemacht
    Finishing,
    Finished,
    /// wir haben abgelehnt, das ist kein fehler
    Rejected,
    Failed,
}

/// was der aufrufer nach einer nachricht machen soll
#[derive(Debug, Clone, PartialEq)]
pub enum ReceiverAction {
    /// offer ist geprüft, jetzt accept oder reject aufrufen
    Decide,
    /// chunk ist gültig und kann in die datei
    Write { index: usize, data: Vec<u8> },
    /// chunk war kaputt, das nack hier zurückschicken
    Send(Message),
}

pub struct ReceiverMachine {
    state: ReceiverState,
    offer: Option<Offer>,
    bitmap: Option<Bitmap>,
    retries: Vec<u8>,
}

impl Default for ReceiverMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl ReceiverMachine {
    pub fn new() -> Self {
        Self {
            state: ReceiverState::WaitingForOffer,
            offer: None,
            bitmap: None,
            retries: Vec::new(),
        }
    }

    /// verarbeitet eine nachricht vom sender. bei einem fehler ist der zustand danach Failed
    pub fn handle(&mut self, msg: Message) -> Result<ReceiverAction> {
        // wenn schon schluss ist ändert sich nichts mehr
        if self.is_over() {
            return Err(CoreError::TransferEnded);
        }

        // jeder fehler landet hier, auch die über ?
        let result = self.step(msg);
        if result.is_err() {
            self.state = ReceiverState::Failed;
        }
        result
    }

    /// annehmen. have sagt welche chunks schon da sind, bei einer neuen datei Bitmap::new
    pub fn accept(&mut self, have: Bitmap) -> Option<Message> {
        let offer = self.offer.as_ref()?;
        if self.state != ReceiverState::Deciding
            || have.chunk_count() != offer.manifest.chunk_count()
        {
            return None;
        }

        let message = have.to_accept();
        // bei einer leeren datei ist schon alles da
        self.state = if have.is_complete() {
            ReceiverState::Finishing
        } else {
            ReceiverState::Receiving
        };
        self.bitmap = Some(have);
        Some(message)
    }

    pub fn reject(&mut self, reason: RejectReason) -> Option<Message> {
        if self.state != ReceiverState::Deciding {
            return None;
        }
        self.state = ReceiverState::Rejected;
        Some(Message::Reject { reason })
    }

    /// die datei ist fertig, gibt das done für den sender zurück
    pub fn finish(&mut self) -> Option<Message> {
        if self.state != ReceiverState::Finishing {
            return None;
        }
        let manifest_hash = self.offer.as_ref()?.manifest.manifest_hash;
        self.state = ReceiverState::Finished;
        Some(Message::Done { manifest_hash })
    }

    /// für timeout oder wenn die verbindung weg ist
    pub fn abort(&mut self) {
        if !self.is_over() {
            self.state = ReceiverState::Failed;
        }
    }

    pub fn state(&self) -> ReceiverState {
        self.state
    }

    pub fn offer(&self) -> Option<&Offer> {
        self.offer.as_ref()
    }

    pub fn is_finished(&self) -> bool {
        self.state == ReceiverState::Finished
    }

    /// vorbei, egal ob gut oder schlecht
    pub fn is_over(&self) -> bool {
        matches!(
            self.state,
            ReceiverState::Finished | ReceiverState::Rejected | ReceiverState::Failed
        )
    }

    fn step(&mut self, msg: Message) -> Result<ReceiverAction> {
        match (self.state, msg) {
            (_, Message::Error { code, message }) => Err(CoreError::RemoteError { code, message }),

            (ReceiverState::WaitingForOffer, msg @ Message::Offer { .. }) => {
                let offer = Offer::from_message(msg)?;
                self.retries = vec![0; offer.manifest.chunk_count()];
                self.offer = Some(offer);
                self.state = ReceiverState::Deciding;
                Ok(ReceiverAction::Decide)
            }

            (ReceiverState::Receiving, Message::Chunk { index, data }) => {
                self.on_chunk(index as usize, data)
            }

            _ => Err(CoreError::UnexpectedMessage {
                expected: "valid message for current state",
            }),
        }
    }

    fn on_chunk(&mut self, index: usize, data: Vec<u8>) -> Result<ReceiverAction> {
        let (Some(offer), Some(bitmap)) = (&self.offer, &mut self.bitmap) else {
            return Err(CoreError::UnexpectedMessage { expected: "Offer" });
        };

        let count = offer.manifest.chunk_count();
        if index >= count {
            return Err(CoreError::ChunkIndexOutOfRange { index, count });
        }
        // den chunk haben wir schon
        if bitmap.get(index) {
            return Err(CoreError::UnexpectedMessage {
                expected: "a missing chunk",
            });
        }

        if hash_chunk(&data) != offer.manifest.chunk_hashes[index] {
            // kaputt, also nochmal anfordern. nach zu vielen versuchen ist schluss
            self.retries[index] += 1;
            if self.retries[index] > MAX_CHUNK_RETRIES {
                return Err(CoreError::HashMismatch);
            }
            return Ok(ReceiverAction::Send(Message::Nack {
                index: index as u32,
            }));
        }

        bitmap.set(index)?;
        if bitmap.is_complete() {
            self.state = ReceiverState::Finishing;
        }
        Ok(ReceiverAction::Write { index, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hashing::hash_reader;
    use pigeonrs_protocol::{ErrorCode, MIN_CHUNK_SIZE};

    // kleine chunks damit wir mit wenig daten mehrere chunks haben
    const SIZE: usize = MIN_CHUNK_SIZE as usize;

    /// 10000 byte, das gibt 3 chunks
    fn data() -> Vec<u8> {
        (0..10_000u32).map(|i| (i % 251) as u8).collect()
    }

    /// das offer so wie es der sender schicken würde
    fn offer_message(data: &[u8]) -> Message {
        let manifest = hash_reader(data, MIN_CHUNK_SIZE).unwrap();
        Offer::new("urlaub.jpg", manifest).unwrap().to_message()
    }

    fn chunk(data: &[u8], index: usize) -> Message {
        let end = ((index + 1) * SIZE).min(data.len());
        Message::Chunk {
            index: index as u32,
            data: data[index * SIZE..end].to_vec(),
        }
    }

    /// maschine die schon das offer hat und auf die entscheidung wartet
    fn deciding(data: &[u8]) -> ReceiverMachine {
        let mut machine = ReceiverMachine::new();
        assert_eq!(
            machine.handle(offer_message(data)).unwrap(),
            ReceiverAction::Decide
        );
        machine
    }

    /// maschine die schon angenommen hat
    fn receiving(data: &[u8]) -> ReceiverMachine {
        let mut machine = deciding(data);
        let count = machine.offer().unwrap().manifest.chunk_count();
        machine.accept(Bitmap::new(count)).unwrap();
        machine
    }

    #[test]
    fn ganzer_ablauf_mit_drei_chunks() {
        let data = data();
        let mut machine = deciding(&data);
        assert_eq!(machine.offer().unwrap().file_name, "urlaub.jpg");

        let accept = machine.accept(Bitmap::new(3)).unwrap();
        assert_eq!(accept, Message::Accept { have: vec![0] });
        assert_eq!(machine.state(), ReceiverState::Receiving);

        for index in 0..3 {
            let action = machine.handle(chunk(&data, index)).unwrap();
            let start = index * SIZE;
            let end = (start + SIZE).min(data.len());
            assert_eq!(
                action,
                ReceiverAction::Write {
                    index,
                    data: data[start..end].to_vec()
                }
            );
        }
        assert_eq!(machine.state(), ReceiverState::Finishing);

        let manifest_hash = machine.offer().unwrap().manifest.manifest_hash;
        assert_eq!(machine.finish(), Some(Message::Done { manifest_hash }));
        assert!(machine.is_finished());
    }

    #[test]
    fn kaputtes_offer_wird_abgelehnt() {
        let mut message = offer_message(&data());
        if let Message::Offer { manifest_hash, .. } = &mut message {
            *manifest_hash = [0; 32];
        }
        let mut machine = ReceiverMachine::new();

        let err = machine.handle(message).unwrap_err();
        assert!(matches!(err, CoreError::ManifestHashMissmatch));
        assert_eq!(err.error_code(), ErrorCode::InvalidMessage);
        assert_eq!(machine.state(), ReceiverState::Failed);
    }

    #[test]
    fn reject_ist_ein_eigener_endzustand() {
        let mut machine = deciding(&data());
        let reject = machine.reject(RejectReason::FileExists);

        assert_eq!(
            reject,
            Some(Message::Reject {
                reason: RejectReason::FileExists
            })
        );
        assert_eq!(machine.state(), ReceiverState::Rejected);
        assert!(machine.is_over());
    }

    #[test]
    fn leere_datei_ist_nach_accept_sofort_fertig() {
        let mut machine = deciding(b"");
        assert_eq!(
            machine.accept(Bitmap::new(0)),
            Some(Message::Accept { have: Vec::new() })
        );
        assert_eq!(machine.state(), ReceiverState::Finishing);
        assert!(machine.finish().is_some());
    }

    #[test]
    fn resume_braucht_nur_die_fehlenden_chunks() {
        let data = data();
        let mut machine = deciding(&data);
        // chunk 0 und 2 sind schon da
        let have = Bitmap::from_bytes(vec![0b0000_0101], 3).unwrap();
        machine.accept(have).unwrap();

        machine.handle(chunk(&data, 1)).unwrap();
        assert_eq!(machine.state(), ReceiverState::Finishing);
    }

    #[test]
    fn vorhandener_chunk_darf_nicht_nochmal_kommen() {
        let data = data();
        let mut machine = receiving(&data);
        machine.handle(chunk(&data, 0)).unwrap();

        let err = machine.handle(chunk(&data, 0)).unwrap_err();
        assert!(matches!(err, CoreError::UnexpectedMessage { .. }));
        assert_eq!(machine.state(), ReceiverState::Failed);
    }

    #[test]
    fn kaputter_chunk_gibt_nack_und_darf_nochmal_kommen() {
        let data = data();
        let mut machine = receiving(&data);
        let broken = Message::Chunk {
            index: 1,
            data: vec![0; SIZE],
        };

        assert_eq!(
            machine.handle(broken).unwrap(),
            ReceiverAction::Send(Message::Nack { index: 1 })
        );
        assert_eq!(machine.state(), ReceiverState::Receiving);

        let action = machine.handle(chunk(&data, 1)).unwrap();
        assert!(matches!(action, ReceiverAction::Write { index: 1, .. }));
    }

    #[test]
    fn zu_oft_kaputt_gibt_hash_mismatch() {
        let data = data();
        let mut machine = receiving(&data);
        let broken = Message::Chunk {
            index: 0,
            data: vec![0; SIZE],
        };

        for _ in 0..MAX_CHUNK_RETRIES {
            machine.handle(broken.clone()).unwrap();
        }

        // einmal mehr und es ist vorbei
        let err = machine.handle(broken).unwrap_err();
        assert!(matches!(err, CoreError::HashMismatch));
        assert_eq!(err.error_code(), ErrorCode::HashMismatch);
        assert_eq!(machine.state(), ReceiverState::Failed);
    }

    #[test]
    fn unbekannter_chunk_index_ist_ungueltig() {
        let mut machine = receiving(&data());
        let err = machine
            .handle(Message::Chunk {
                index: 7,
                data: vec![1, 2, 3],
            })
            .unwrap_err();

        assert!(matches!(
            err,
            CoreError::ChunkIndexOutOfRange { index: 7, count: 3 }
        ));
        assert_eq!(machine.state(), ReceiverState::Failed);
    }

    #[test]
    fn falsche_nachricht_im_zustand_fuehrt_zu_failed() {
        // chunk obwohl noch kein offer da ist
        let mut machine = ReceiverMachine::new();
        let err = machine.handle(chunk(&data(), 0)).unwrap_err();
        assert_eq!(err.error_code(), ErrorCode::InvalidMessage);
        assert_eq!(machine.state(), ReceiverState::Failed);

        // chunk obwohl noch entschieden wird
        let mut machine = deciding(&data());
        assert!(machine.handle(chunk(&data(), 0)).is_err());
        assert_eq!(machine.state(), ReceiverState::Failed);
    }

    #[test]
    fn error_vom_sender_bricht_ab() {
        let mut machine = receiving(&data());
        let err = machine
            .handle(Message::Error {
                code: ErrorCode::Internal,
                message: "kaputt".to_string(),
            })
            .unwrap_err();

        assert!(matches!(err, CoreError::RemoteError { .. }));
        assert_eq!(machine.state(), ReceiverState::Failed);
    }

    #[test]
    fn endzustaende_bleiben_endgueltig() {
        let mut machine = deciding(b"");
        machine.accept(Bitmap::new(0)).unwrap();
        machine.finish().unwrap();

        let err = machine
            .handle(Message::Error {
                code: ErrorCode::Internal,
                message: "zu spät".to_string(),
            })
            .unwrap_err();
        assert!(matches!(err, CoreError::TransferEnded));
        machine.abort();
        assert_eq!(machine.finish(), None);
        assert_eq!(machine.reject(RejectReason::Declined), None);
        assert_eq!(machine.state(), ReceiverState::Finished);
    }

    #[test]
    fn abort_bei_timeout_oder_verbindung_weg() {
        let mut machine = receiving(&data());
        machine.abort();
        assert_eq!(machine.state(), ReceiverState::Failed);
    }

    #[test]
    fn accept_geht_nur_beim_entscheiden_und_mit_passender_bitmap() {
        let mut machine = ReceiverMachine::new();
        assert_eq!(machine.accept(Bitmap::new(3)), None);

        // bitmap für 5 chunks, die datei hat aber nur 3
        let mut machine = deciding(&data());
        assert_eq!(machine.accept(Bitmap::new(5)), None);
        assert_eq!(machine.state(), ReceiverState::Deciding);

        // finish geht erst wenn alle chunks da sind
        machine.accept(Bitmap::new(3)).unwrap();
        assert_eq!(machine.finish(), None);
        assert_eq!(machine.state(), ReceiverState::Receiving);
    }
}
