use crate::error::{CoreError, Result};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

pub const CHUNK_SIZE: usize = 1024 * 1024; //temporary until PR is merged
pub const MIN_CHUNK_SIZE: usize = 4 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileDigest {
    pub file_size: u64,
    pub chunk_hashes: Vec<[u8; 32]>,
    pub manifest_hash: [u8; 32],
}

/*
pub fn hash_file(path: &Path) -> Result<FileDigest> {
    let file = File::open(path).map_err(|source| CoreError::Open {
        path: path.to_path_buf(),
        source,
    })?;

    hash_reader(file, CHUNK_SIZE)
}

pub fn hash_reader<R: Read>(mut r: R, chunk_size: usize) -> Result<FileDigest> {
    //check ob chumk_size zwischen MIN_CHUNK_SIZE and CHUNK_SIZE liegt (..= -> von bis einschließlich), wenn nicht dann Err
    if !(MIN_CHUNK_SIZE..=CHUNK_SIZE).contains(&chunk_size) {
        Err(CoreError::InvalidChunkSize(chunk_size))
    }

    Ok(FileDigest {})
}*/

pub fn hash_chunk(data: &[u8]) -> [u8; 32] {
    *blake3::hash(data).as_bytes()
}
