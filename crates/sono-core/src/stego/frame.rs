//! Byte framing: header, Reed-Solomon error correction, interleaving, checksums.

use reed_solomon::{Decoder, Encoder};

use crate::Error;

pub const MAGIC: [u8; 2] = *b"SN";
pub const VERSION: u8 = 1;
pub const FLAG_ENCRYPTED: u8 = 1;
const HEADER_DATA: usize = 8;
const HEADER_ECC: usize = 8;
pub const HEADER_BYTES: usize = HEADER_DATA + HEADER_ECC;
const BLOCK_DATA: usize = 223;
const BLOCK_ECC: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub flags: u8,
    /// Length of the body before error correction.
    pub body_len: u32,
}

impl Header {
    pub fn encrypted(&self) -> bool {
        self.flags & FLAG_ENCRYPTED != 0
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut d = Vec::with_capacity(HEADER_DATA);
        d.extend_from_slice(&MAGIC);
        d.push(VERSION);
        d.push(self.flags);
        d.extend_from_slice(&self.body_len.to_le_bytes());
        Encoder::new(HEADER_ECC).encode(&d).to_vec()
    }

    pub fn decode(bytes: &[u8]) -> Option<Header> {
        let buf = bytes.get(..HEADER_BYTES)?;
        let fixed = Decoder::new(HEADER_ECC).correct(buf, None).ok()?;
        let d = fixed.data();
        if d[..2] != MAGIC || d[2] != VERSION {
            return None;
        }
        let body_len = u32::from_le_bytes(d[4..8].try_into().ok()?);
        (body_len > 0 && body_len < 64 << 20).then_some(Header {
            flags: d[3],
            body_len,
        })
    }
}

fn block_sizes(len: usize) -> Vec<usize> {
    let blocks = len.div_ceil(BLOCK_DATA).max(1);
    (0..blocks)
        .map(|i| len / blocks + usize::from(i < len % blocks))
        .collect()
}

/// Length after error correction.
pub fn coded_len(len: usize) -> usize {
    len + BLOCK_ECC * block_sizes(len).len()
}

/// The largest body that fits in `coded` bytes.
pub fn max_body_for(coded: usize) -> usize {
    let mut len = coded * BLOCK_DATA / (BLOCK_DATA + BLOCK_ECC);
    while len > 0 && coded_len(len) > coded {
        len -= 1;
    }
    len
}

/// Reed-Solomon encode in blocks, then interleave the blocks byte by byte, so a burst of
/// damage (one bad symbol in the audio) is spread thinly across many blocks.
pub fn encode_body(body: &[u8]) -> Vec<u8> {
    let enc = Encoder::new(BLOCK_ECC);
    let mut pos = 0;
    let words: Vec<Vec<u8>> = block_sizes(body.len())
        .into_iter()
        .map(|n| {
            let w = enc.encode(&body[pos..pos + n]).to_vec();
            pos += n;
            w
        })
        .collect();
    let longest = words.iter().map(Vec::len).max().unwrap_or(0);
    let mut out = Vec::with_capacity(coded_len(body.len()));
    for i in 0..longest {
        for w in &words {
            if let Some(&b) = w.get(i) {
                out.push(b);
            }
        }
    }
    out
}

pub fn decode_body(coded: &[u8], body_len: usize) -> Result<Vec<u8>, Error> {
    let sizes: Vec<usize> = block_sizes(body_len)
        .into_iter()
        .map(|n| n + BLOCK_ECC)
        .collect();
    if coded.len() < sizes.iter().sum() {
        return Err(Error::Damaged);
    }
    let mut words: Vec<Vec<u8>> = sizes.iter().map(|&n| Vec::with_capacity(n)).collect();
    let mut it = coded.iter();
    for i in 0..sizes.iter().copied().max().unwrap_or(0) {
        for (w, &n) in words.iter_mut().zip(&sizes) {
            if i < n {
                w.push(*it.next().ok_or(Error::Damaged)?);
            }
        }
    }
    let dec = Decoder::new(BLOCK_ECC);
    let mut body = Vec::with_capacity(body_len);
    for w in words {
        let fixed = dec.correct(&w, None).map_err(|_| Error::Damaged)?;
        body.extend_from_slice(fixed.data());
    }
    Ok(body)
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

pub fn bytes_to_bits(bytes: &[u8]) -> Vec<bool> {
    bytes
        .iter()
        .flat_map(|&b| (0..8).rev().map(move |i| b >> i & 1 == 1))
        .collect()
}

pub fn bits_to_bytes(bits: &[bool]) -> Vec<u8> {
    bits.chunks(8)
        .filter(|c| c.len() == 8)
        .map(|c| c.iter().fold(0u8, |a, &b| a << 1 | b as u8))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_roundtrip_survives_errors() {
        let h = Header {
            flags: FLAG_ENCRYPTED,
            body_len: 1234,
        };
        let mut b = h.encode();
        assert_eq!(b.len(), HEADER_BYTES);
        b[0] ^= 0xFF;
        b[5] ^= 0x0F;
        assert_eq!(Header::decode(&b), Some(h));
        assert_eq!(Header::decode(&[0u8; HEADER_BYTES]), None);
    }

    #[test]
    fn body_roundtrip_corrects_bursts() {
        let body: Vec<u8> = (0..1000u32).map(|i| (i * 7 % 251) as u8).collect();
        let mut coded = encode_body(&body);
        assert_eq!(coded.len(), coded_len(body.len()));
        for b in &mut coded[300..340] {
            *b ^= 0xA5; // a 40-byte burst
        }
        assert_eq!(decode_body(&coded, body.len()).unwrap(), body);
    }

    #[test]
    fn capacity_math_is_consistent() {
        for coded in [40usize, 255, 256, 1000, 5000] {
            let m = max_body_for(coded);
            assert!(
                coded_len(m) <= coded && coded_len(m + 1) > coded,
                "coded={coded} m={m}"
            );
        }
    }

    #[test]
    fn bits_roundtrip_and_crc() {
        assert_eq!(bits_to_bytes(&bytes_to_bits(b"Sono")), b"Sono");
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
