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
