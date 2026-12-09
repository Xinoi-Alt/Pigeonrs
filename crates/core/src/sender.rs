use crate::SenderState::Sending;
use crate::error::{CoreError, Result};
use crate::{Bitmap, offer::Offer, sender::SenderState::WaitingForAccept};
use pigeonrs_protocol::MAX_CHUNK_RETRIES;
use pigeonrs_protocol::Message::{self, Accept};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SenderState {
    Start,
    WaitingForAccept,
    Sending,
    WaitingForDone,
    Finished,
    Failed,
}

pub struct SenderMachine {
    offer: Offer,
    state: SenderState,
    queue: VecDeque<usize>,
    retries: Vec<u8>,
}

impl SenderMachine {
    /// neue Maschine im Zustand Start, noch nichts gesendet
    pub fn new(offer: Offer) -> Self {
        let chunk_count = offer.manifest.chunk_count();
        Self {
            offer,
            state: SenderState::Start,
            queue: VecDeque::new(),
            retries: vec![0; chunk_count],
        }
    }

    /// liefert offer-nachricht und wartet dann auf accept
    pub fn start(&mut self) -> Message {
        self.state = SenderState::WaitingForAccept;
        self.offer.to_message()
    }

    /// Verarbeitet eine Nachricht von Empfänger und prüft ob sie passend zu aktuellem Zustand ist
    /// bei Fehler wechselt der Zustand zu Failed und bleibt da
    pub fn handle(&mut self, msg: Message) -> Result<()> {
        match (self.state, msg) {
            // holt fehlende chunks aus der bitmap in die queue
            (SenderState::WaitingForAccept, Message::Accept { have }) => {
                let bitmap = Bitmap::from_bytes(have, self.offer.manifest.chunk_count())?;
                self.queue = bitmap.missing().collect();
                self.state = if self.queue.is_empty() {
                    SenderState::WaitingForDone
                } else {
                    SenderState::Sending
                };
            }

            (SenderState::Sending | SenderState::WaitingForDone, Message::Nack { index }) => {
                let index = index as usize;
                let count = match self.retries.get_mut(index) {
                    Some(count) => count,
                    None => {
                        self.state = SenderState::Failed;
                        return Err(CoreError::ChunkIndexOutOfRange {
                            index,
                            count: self.retries.len(),
                        });
                    }
                };

                *count += 1;
                if *count > MAX_CHUNK_RETRIES {
                    self.state = SenderState::Failed;
                    return Err(CoreError::TooManyRetries { index });
                }

                self.queue.push_back(index);
                self.state = SenderState::Sending;
            }

            (SenderState::WaitingForDone, Message::Done { manifest_hash }) => {
                let hash = self.offer.manifest.manifest_hash;
                if hash != manifest_hash {
                    self.state = SenderState::Failed;
                    return Err(CoreError::ManifestHashMissmatch);
                }
                self.state = SenderState::Finished;
            }

            (_, Message::Reject { reason }) => {
                self.state = SenderState::Failed;
                return Err(CoreError::Rejected((reason)));
            }

            (_, Message::Error { code, message }) => {
                self.state = SenderState::Failed;
                return Err(CoreError::RemoteError { code, message });
            }
            _ => {
                self.state = SenderState::Failed;
                return Err(CoreError::UnexpectedMessage {
                    expected: "valid message for current state",
                });
            }
        }
        Ok(())
    }

    /// Nächster Chunk den der Aufrufer aus der Datei lesen und senden soll
    /// wechselt zu WaitingForDone wenn fertig
    pub fn next_chunk(&mut self) -> Option<usize> {
        match self.state {
            SenderState::Sending => {
                let chunk = self.queue.pop_front();
                if self.queue.is_empty() {
                    self.state = SenderState::WaitingForDone;
                }

                chunk
            }
            _ => None,
        }
    }
    /// getter: aktueller Zustand
    pub fn state(&self) -> SenderState {
        self.state
    }
    /// getter: erfolgreich?
    pub fn is_finished(&self) -> bool {
        self.state == SenderState::Finished
    }
}
