use crate::error::{CoreError, Result};
use crate::file_writer::is_safe_file_name;
use crate::manifest::Manifest;
use pigeonrs_protocol::{MAX_MESSAGE_LEN, Message};

/// geprüpfte Offer-Nachricht: Dateiname + Manifest
/// Nur zwei Wege -> 'new' bei Sender, 'from_messagfe' bei Empänger
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub file_name: String,
    pub manifest: Manifest,
}

impl Offer {
    /// Sender baut Offer und prüft Name und Größe
    pub fn new(file_name: impl Into<String>, manifest: Manifest) -> Result<Self> {
        let offer = Self {
            file_name: file_name.into(),
            manifest,
        };
        offer.check_file_name()?;

        // Protokoll 9: bei kleinen Chunk-Größen kann die Hash-Liste über 4 MiB wachsen
        let len = offer.to_message().to_bytes()?.len();
        if len > MAX_MESSAGE_LEN as usize {
            return Err(CoreError::OfferTooLarge { len });
        }
        Ok(offer)
    }

    /// Empänger macht aus empfangnder Nachricht ein Offer
    pub fn from_message(message: Message) -> Result<Self> {
        let Message::Offer {
            file_name,
            file_size,
            chunk_size,
            chunk_hashes,
            manifest_hash,
        } = message
        else {
            return Err(CoreError::UnexpectedMessage { expected: "Offer" });
        };

        let offer = Self {
            file_name,
            manifest: Manifest::from_parts(file_size, chunk_size, chunk_hashes, manifest_hash)?,
        };
        offer.check_file_name()?;
        Ok(offer)
    }

    /// Die `Offer`-Nachricht für den Empfänger.
    pub fn to_message(&self) -> Message {
        Message::Offer {
            file_name: self.file_name.clone(),
            file_size: self.manifest.file_size,
            chunk_size: self.manifest.chunk_size,
            chunk_hashes: self.manifest.chunk_hashes.clone(),
            manifest_hash: self.manifest.manifest_hash,
        }
    }

    fn check_file_name(&self) -> Result<()> {
        if is_safe_file_name(&self.file_name) {
            Ok(())
        } else {
            Err(CoreError::InvalidFileName {
                name: self.file_name.clone(),
            })
        }
    }
}
