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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hashing::compute_manifest_hash;
    use pigeonrs_protocol::{CHUNK_SIZE, ErrorCode, MAX_FILE_SIZE, MIN_CHUNK_SIZE};

    const MIB: u64 = 1024 * 1024;

    fn manifest() -> Manifest {
        // 2,5 MiB → 3 Chunks
        Manifest::from_chunk_hashes(2 * MIB + MIB / 2, CHUNK_SIZE, vec![[7; 32]; 3]).unwrap()
    }

    #[test]
    fn offer_roundtrip_ueber_die_nachricht() {
        let offer = Offer::new("urlaub.jpg", manifest()).unwrap();

        // wirklich durch postcard, so wie es über das Netz geht
        let bytes = offer.to_message().to_bytes().unwrap();
        let back = Offer::from_message(Message::from_bytes(&bytes).unwrap()).unwrap();

        assert_eq!(back, offer);
    }

    #[test]
    fn unsichere_dateinamen_werden_auf_beiden_seiten_abgelehnt() {
        for name in [
            "",
            ".",
            "..",
            "../x",
            "a/b",
            "a\\b",
            "a\0b",
            "a\nb",
            &"a".repeat(256),
        ] {
            assert!(
                matches!(
                    Offer::new(name, manifest()),
                    Err(CoreError::InvalidFileName { .. })
                ),
                "Sender: {name:?}"
            );

            // der Empfänger traut dem Sender nicht: Nachricht von Hand gebaut
            let mut message = Offer::new("ok.txt", manifest()).unwrap().to_message();
            if let Message::Offer { file_name, .. } = &mut message {
                *file_name = name.to_string();
            }
            assert!(
                matches!(
                    Offer::from_message(message),
                    Err(CoreError::InvalidFileName { .. })
                ),
                "Empfänger: {name:?}"
            );
        }
    }

    #[test]
    fn empfaenger_lehnt_ein_kaputtes_manifest_ab() {
        let good = Offer::new("a.bin", manifest()).unwrap().to_message();

        // falscher Manifest-Hash
        let mut message = good.clone();
        if let Message::Offer { manifest_hash, .. } = &mut message {
            *manifest_hash = [0; 32];
        }
        assert!(matches!(
            Offer::from_message(message),
            Err(CoreError::ManifestHashMissmatch)
        ));

        // falsche Anzahl Hashes (Manifest-Hash passt zur gekürzten Liste, aber nicht zur Größe)
        let mut message = good.clone();
        if let Message::Offer {
            chunk_hashes,
            manifest_hash,
            ..
        } = &mut message
        {
            chunk_hashes.pop();
            *manifest_hash = compute_manifest_hash(chunk_hashes);
        }
        assert!(matches!(
            Offer::from_message(message),
            Err(CoreError::ChunkCountMissmatch {
                expected: 3,
                found: 2
            })
        ));

        // Chunk-Größe außerhalb der Grenzen
        let mut message = good.clone();
        if let Message::Offer { chunk_size, .. } = &mut message {
            *chunk_size = MIN_CHUNK_SIZE - 1;
        }
        assert!(matches!(
            Offer::from_message(message),
            Err(CoreError::InvalidChunkSize(_))
        ));

        // Datei über 64 GiB
        let mut message = good;
        if let Message::Offer { file_size, .. } = &mut message {
            *file_size = MAX_FILE_SIZE + 1;
        }
        let err = Offer::from_message(message).unwrap_err();
        assert!(matches!(err, CoreError::FileTooLarge { .. }));
        assert_eq!(err.error_code(), ErrorCode::TooLarge);
    }

    #[test]
    fn zu_grosses_offer_wird_vom_sender_abgelehnt() {
        // 4 KiB pro Chunk und 128 Ki + 1 Chunks → die Hashes allein sind über 4 MiB
        let count = 131_073;
        let file_size = count as u64 * u64::from(MIN_CHUNK_SIZE);
        let big =
            Manifest::from_chunk_hashes(file_size, MIN_CHUNK_SIZE, vec![[1; 32]; count]).unwrap();

        let err = Offer::new("riesig.bin", big).unwrap_err();
        assert!(matches!(err, CoreError::OfferTooLarge { .. }));
        assert_eq!(err.error_code(), ErrorCode::TooLarge);
    }
}
