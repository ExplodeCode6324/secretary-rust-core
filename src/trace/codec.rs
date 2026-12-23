//! Physical bounds count every byte, including the checksum. Only the final
//! piece carries the total length and whole-item SHA-256. Each physical piece
//! also authenticates its own ordering metadata against accidental corruption.
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{self, ErrorKind, Read};
use uuid::Uuid;

pub const VOLUME_LIMIT: u64 = 16 * 1024 * 1024;
pub const FRAME_LIMIT: usize = 65536;
pub const OVERHEAD: usize = 4 + 1 + 16 + 8 + 8 + 32 + 32;
pub(super) fn invalid() -> io::Error {
    ErrorKind::InvalidData.into()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub item: [u8; 16],
    pub index: u64,
    pub bytes: Vec<u8>,
    pub total: u64,
    pub digest: [u8; 32],
    pub end: bool,
    checksum: [u8; 32],
}
impl Piece {
    pub fn encoded_len(&self) -> usize {
        OVERHEAD + self.bytes.len()
    }
    fn prefix(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.encoded_len());
        out.extend((self.encoded_len() as u32).to_le_bytes());
        out.push(self.end as u8);
        out.extend(self.item);
        out.extend(self.index.to_le_bytes());
        out.extend(self.total.to_le_bytes());
        out.extend(self.digest);
        out.extend(&self.bytes);
        out
    }
    pub(super) fn frame(&self) -> Vec<u8> {
        let mut out = self.prefix();
        out.extend(self.checksum);
        out
    }
    pub(super) fn parse(buf: &[u8]) -> io::Result<Self> {
        if !(OVERHEAD..=FRAME_LIMIT).contains(&buf.len())
            || u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize != buf.len()
            || buf[4] > 1
        {
            return Err(invalid());
        }
        let split = buf.len() - 32;
        if Sha256::digest(&buf[..split])[..] != buf[split..] {
            return Err(invalid());
        }
        Ok(Self {
            item: buf[5..21].try_into().unwrap(),
            index: u64::from_le_bytes(buf[21..29].try_into().unwrap()),
            total: u64::from_le_bytes(buf[29..37].try_into().unwrap()),
            digest: buf[37..69].try_into().unwrap(),
            bytes: buf[69..split].to_vec(),
            end: buf[4] == 1,
            checksum: buf[split..].try_into().unwrap(),
        })
    }
}

pub fn encode<R: Read>(
    input: R,
    max: usize,
    mut emit: impl FnMut(Piece) -> io::Result<()>,
) -> io::Result<()> {
    use std::io::BufRead;
    if !(OVERHEAD + 1..=FRAME_LIMIT).contains(&max) {
        return Err(invalid());
    }
    let mut input = std::io::BufReader::new(input);
    let (mut hash, mut total) = (Sha256::new(), 0u64);
    let item = *Uuid::new_v4().as_bytes();
    for index in 0..=u64::MAX {
        let mut bytes = Vec::with_capacity(max - OVERHEAD);
        (&mut input)
            .take((max - OVERHEAD) as u64)
            .read_to_end(&mut bytes)?;
        total = total.checked_add(bytes.len() as u64).ok_or_else(invalid)?;
        hash.update(&bytes);
        let end = input.fill_buf()?.is_empty();
        let mut p = Piece {
            item,
            index,
            bytes,
            total: if end { total } else { 0 },
            digest: if end {
                hash.clone().finalize().into()
            } else {
                [0; 32]
            },
            end,
            checksum: [0; 32],
        };
        p.checksum = Sha256::digest(p.prefix()).into();
        emit(p)?;
        if end {
            return Ok(());
        }
    }
    Err(invalid())
}

/// Constant-space verification for ordered input from the volume reader.
/// Per-piece bytes are provisional until finish succeeds. Nothing is
/// published from this state. Use decode for a replayable transport buffer.
#[derive(Default)]
pub struct Verifier {
    item: Option<[u8; 16]>,
    hash: Sha256,
    next: u64,
    size: u64,
    ended: bool,
    failed: bool,
}
impl Verifier {
    pub fn push(&mut self, p: &Piece) -> io::Result<()> {
        if self.failed {
            return Err(invalid());
        }
        self.failed = true;
        if self.ended
            || self.next != p.index
            || self.item.is_some_and(|id| id != p.item)
            || p.encoded_len() > FRAME_LIMIT
            || Sha256::digest(p.prefix())[..] != p.checksum
            || (!p.end && (p.total != 0 || p.digest != [0; 32]))
        {
            return Err(invalid());
        }
        self.item = Some(p.item);
        self.size = self
            .size
            .checked_add(p.bytes.len() as u64)
            .ok_or_else(invalid)?;
        self.hash.update(&p.bytes);
        self.next = self.next.checked_add(1).ok_or_else(invalid)?;
        if p.end {
            if p.total != self.size || self.hash.clone().finalize()[..] != p.digest {
                return Err(invalid());
            }
            self.ended = true;
        }
        self.failed = false;
        Ok(())
    }
    pub fn finish(self) -> io::Result<u64> {
        if self.failed || !self.ended {
            Err(invalid())
        } else {
            Ok(self.size)
        }
    }
}

pub fn decode(
    pieces: &[Piece],
    page: usize,
    mut emit: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let first = pieces.first().ok_or_else(invalid)?;
    if page == 0 {
        return Err(invalid());
    }
    let mut ordered = BTreeMap::new();
    for p in pieces {
        if p.item != first.item || ordered.insert(p.index, p).is_some_and(|prev| prev != p) {
            return Err(invalid());
        }
    }
    let mut verifier = Verifier::default();
    for p in ordered.values() {
        verifier.push(p)?;
    }
    verifier.finish()?;
    // Never expose a partial item while its end or checksum is unverified.
    for piece in ordered.values() {
        for chunk in piece.bytes.chunks(page) {
            emit(chunk)?;
        }
    }
    Ok(())
}
