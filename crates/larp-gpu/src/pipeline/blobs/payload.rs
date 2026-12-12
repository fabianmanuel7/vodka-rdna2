//! Ownership for synchronous pipeline-cache reads. On disk the header remains in
//! the original allocation; only the checked payload is exposed to the driver.
use std::sync::Arc;

/// An entry's header: [`TAG`], the blob's length (u64, little-endian) and
/// the first 16 bytes of its blake3 hash; the blob follows.
const TAG: &[u8; 8] = b"VICBLOB1";
pub(super) const HEADER: usize = 8 + 8 + 16;

pub(super) fn header(blob: &[u8]) -> [u8; HEADER] {
    let mut header = [0u8; HEADER];
    header[..8].copy_from_slice(TAG);
    header[8..16].copy_from_slice(&(blob.len() as u64).to_le_bytes());
    header[16..].copy_from_slice(&blake3::hash(blob).as_bytes()[..16]);
    header
}

pub(super) fn validated_payload(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.len() <= HEADER || &bytes[..8] != TAG {
        return None;
    }
    let payload = &bytes[HEADER..];
    let expected = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    (expected == payload.len() as u64
        && bytes[16..HEADER] == blake3::hash(payload).as_bytes()[..16])
        .then_some(payload)
}

pub(super) struct Payload(Storage);

enum Storage {
    Queued(Arc<[u8]>),
    Disk(Vec<u8>),
}

impl Payload {
    pub(super) fn queued(blob: Arc<[u8]>) -> Self {
        Self(Storage::Queued(blob))
    }

    pub(super) fn from_disk(bytes: Vec<u8>) -> Option<Self> {
        validated_payload(&bytes)?;
        Some(Self(Storage::Disk(bytes)))
    }

    pub(super) fn as_slice(&self) -> &[u8] {
        match &self.0 {
            Storage::Queued(blob) => blob,
            Storage::Disk(bytes) => &bytes[HEADER..],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(blob: &[u8]) -> Vec<u8> {
        [header(blob).as_slice(), blob].concat()
    }

    #[test]
    fn disk_read_borrows_only_payload_from_original_allocation() {
        for size in [1, 4096, 1024 * 1024] {
            let expected = vec![0x5a; size];
            let bytes = entry(&expected);
            let start = bytes[HEADER..].as_ptr();
            let payload = Payload::from_disk(bytes).unwrap();
            assert_eq!(payload.as_slice().as_ptr(), start);
            assert_eq!(payload.as_slice().len(), size);
            assert_eq!(payload.as_slice(), expected);
        }
    }

    #[test]
    fn queued_read_shares_writer_storage_and_outlives_removal() {
        let writer: Arc<[u8]> = Arc::from(b"queued entry".as_slice());
        let payload = Payload::queued(Arc::clone(&writer));
        assert_eq!(payload.as_slice().as_ptr(), writer.as_ptr());
        drop(writer);
        assert_eq!(payload.as_slice(), b"queued entry");
    }

    #[test]
    fn disk_read_rejects_empty_truncated_appended_and_corrupted_entries() {
        assert!(Payload::from_disk(entry(&[])).is_none());
        let valid = entry(b"disk entry");
        for len in 0..valid.len() {
            assert!(Payload::from_disk(valid[..len].to_vec()).is_none());
        }
        for i in 0..valid.len() {
            let mut damaged = valid.clone();
            damaged[i] ^= 1;
            assert!(Payload::from_disk(damaged).is_none());
        }
        let mut longer = valid;
        longer.push(0);
        assert!(Payload::from_disk(longer).is_none());
    }
}
