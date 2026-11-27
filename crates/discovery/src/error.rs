use thiserror::Error;
use crate::MAX_NAME_LEN;

use std::io;

#[derive(Debug, Error)]
pub enum DiscoveryError {
    #[error("failed to bind to {address}")]
    Bind {
        address: String,
        source: io::Error,
    },

   #[error("set broadcast failed")]
   EnableBroadcast {
    source: io::Error
   },

   #[error("sending to {target} failed")]
   Send {
    target: String,
    source: io::Error
   },

   #[error("receiving failed")]
   Receive {
    source: io::Error
   }, 

   #[error("name must be from 1 to {MAX_NAME_LEN} bytes, got {length}")]
    InvalidDeviceName {
        length: usize
   },

   #[error("invalid packet length: {length} bytes")]
   InvalidPacketLength {
        length: usize
   },

   #[error("package does not start with magic bytes")]
   WrongMagic,

   #[error("version {found} is unsupported, need {expected}")]
   UnsupportedVersion {
    expected: u8,
    found: u8
   },

   #[error("invalid utf8")]
   InvalidUtf8 {
    source: std::string::FromUtf8Error
   }
}

pub type Result<T> = std::result::Result<T, DiscoveryError>;
