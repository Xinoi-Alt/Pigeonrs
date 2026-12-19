use crate::error::{CoreError, Result};
use crate::{Bitmap, offer::Offer};
use pigeonrs_protocol::MAX_CHUNK_RETRIES;
use pigeonrs_protocol::Message::{self};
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
    sent: Vec<bool>,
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
            sent: vec![false; chunk_count],
        }
    }

    /// liefert offer-nachricht und wartet dann auf accept
    pub fn start(&mut self) -> Result<Message> {
        if self.state != SenderState::Start {
            return Err(CoreError::AlreadyStarted);
        }
        self.state = SenderState::WaitingForAccept;
        Ok(self.offer.to_message())
    }

    /// Verarbeitet eine Nachricht von Empfänger und prüft ob sie passend zu aktuellem Zustand ist
    /// bei Fehler wechselt der Zustand zu Failed und bleibt da
    pub fn handle(&mut self, msg: Message) -> Result<()> {
        if self.state == SenderState::Finished || self.state == SenderState::Failed {
            return Err(CoreError::TransferEnded);
        }
        match (self.state, msg) {
            // holt fehlende chunks aus der bitmap in die queue
            (SenderState::WaitingForAccept, Message::Accept { have }) => {
                let bitmap = match Bitmap::from_bytes(have, self.offer.manifest.chunk_count()) {
                    Ok(bitmap) => bitmap,
                    Err(e) => {
                        self.state = SenderState::Failed;
                        return Err(e);
                    }
                };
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

                if !self.sent[index] {
                    self.state = SenderState::Failed;
                    return Err(CoreError::NackForUnsentChunk { index });
                }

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
                return Err(CoreError::Rejected(reason));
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

                if let Some(index) = chunk {
                    self.sent[index] = true
                }
                if self.queue.is_empty() {
                    self.state = SenderState::WaitingForDone;
                }

                chunk
            }
            _ => None,
        }
    }

    pub fn pending_chunks(&self) -> usize {
        self.queue.len()
    }

    /// ruft Netzwerkschicht bei Timeout oder Verbindungsabbruch auf
    pub fn abort(&mut self) {
        if self.state != SenderState::Finished && self.state != SenderState::Failed {
            self.state = SenderState::Failed;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Manifest;
    use pigeonrs_protocol::{CHUNK_SIZE, MAX_CHUNK_RETRIES};

    const MIB: u64 = 1024 * 1024;

    /// Maschine für eine 2,5-MiB-Datei -> 3 Chunks
    fn machine() -> SenderMachine {
        let manifest =
            Manifest::from_chunk_hashes(2 * MIB + MIB / 2, CHUNK_SIZE, vec![[7; 32]; 3]).unwrap();
        SenderMachine::new(Offer::new("urlaub.jpg", manifest).unwrap())
    }

    #[test]
    fn ablauf_mit_resume_und_nack() {
        let mut machine = machine();

        let offer = machine.start().unwrap();
        assert!(matches!(offer, Message::Offer { .. }));
        assert_eq!(machine.state(), SenderState::WaitingForAccept);

        // Empfänger hat Chunk 0 und 2 schon -> nur Chunk 1 fehlt
        machine
            .handle(Message::Accept {
                have: vec![0b0000_0101],
            })
            .unwrap();
        assert_eq!(machine.next_chunk(), Some(1));
        assert_eq!(machine.next_chunk(), None);
        assert_eq!(machine.state(), SenderState::WaitingForDone);

        // Chunk 1 kam kaputt an -> wird nochmal gesendet
        machine.handle(Message::Nack { index: 1 }).unwrap();
        assert_eq!(machine.next_chunk(), Some(1));

        // Empfänger meldet den richtigen Manifest-Hash
        let manifest_hash = machine.offer.manifest.manifest_hash;
        machine.handle(Message::Done { manifest_hash }).unwrap();
        assert!(machine.is_finished());
    }

    #[test]
    fn zu_viele_nacks_brechen_ab() {
        let mut machine = machine();
        machine.start().unwrap();
        machine.handle(Message::Accept { have: vec![0] }).unwrap();
        machine.next_chunk();

        // die erlaubten Wiederholungen gehen durch
        for _ in 0..MAX_CHUNK_RETRIES {
            machine.handle(Message::Nack { index: 0 }).unwrap();
        }

        // eine mehr -> Abbruch
        let err = machine.handle(Message::Nack { index: 0 }).unwrap_err();
        assert!(matches!(err, CoreError::TooManyRetries { index: 0 }));
        assert_eq!(machine.state(), SenderState::Failed);
    }
}
