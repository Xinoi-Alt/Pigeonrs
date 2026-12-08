use crate::error::{CoreError, Result};
use pigeonrs_protocol::Message;

/// Bitmap der Chunks, die der Empfänger schon gütlig hat
/// Chunk 'i' ist in Byte 'i/8' oder 'i % 8' je nach niedrigstwertiges Bit
/// Bit 1 = Chunk da, Bit 0 = Chunk fehlt
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    bits: Vec<u8>,
    chunk_count: usize,
}

impl Bitmap {
    ///neue Übertragung -> alles 0
    pub fn new(chunk_count: usize) -> Self {
        Self {
            bits: vec![0; chunk_count.div_ceil(8)],
            chunk_count,
        }
    }

    /// Bitmap wird aus Bytes eines 'Accept'
    pub fn from_bytes(mut bytes: Vec<u8>, chunk_count: usize) -> Result<Self> {
        let expected = chunk_count.div_ceil(8);
        if bytes.len() != expected {
            return Err(CoreError::InvalidBitmap {
                expected,
                found: bytes.len(),
            });
        }
        // Padding-Bits im letzten Byte löschen (bei 10 Chunks: Bits 2..=7 von Byte 1)
        // Pattern passt nur wenn es ein letztes Byte gibt und chunk_count % 8 in 1..=7 liegt
        if let (Some(last), spare @ 1..=7) = (bytes.last_mut(), chunk_count % 8) {
            // Maske: spare=2 -> 0b0000_0011, behält nur die unteren `spare` Bits
            *last &= (1u8 << spare) - 1;
        }
        Ok(Self {
            bits: bytes,
            chunk_count,
        })
    }

    /// getter für chunk_count
    pub fn chunk_count(&self) -> usize {
        self.chunk_count
    }

    /// Ist Chunk 'index' schon gültig?
    pub fn get(&self, index: usize) -> bool {
        index < self.chunk_count && self.bits[index / 8] & (1 << (index % 8)) != 0
    }

    /// Markiert Chunk `index` als vorhanden
    pub fn set(&mut self, index: usize) -> Result<()> {
        if index >= self.chunk_count {
            return Err(CoreError::ChunkIndexOutOfRange {
                index,
                count: self.chunk_count,
            });
        }
        // setzt index chunk-bit auf 1
        self.bits[index / 8] |= 1 << (index % 8);
        Ok(())
    }

    /// Wie viele Chunks ligen vor
    pub fn count_have(&self) -> usize {
        self.bits.iter().map(|b| b.count_ones() as usize).sum()
    }

    /// Liegen alle Chunks vor?
    pub fn is_complete(&self) -> bool {
        self.count_have() == self.chunk_count
    }

    /// fehlende Chunks, aufsteigend -> also alle die der Sender senden muss
    pub fn missing(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.chunk_count).filter(|&index| !self.get(index))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bits
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bits
    }

    /// schließlich die Accept-Nachricht des Empfängers
    pub fn to_accept(&self) -> Message {
        Message::Accept {
            have: self.bits.clone(),
        }
    }
}
