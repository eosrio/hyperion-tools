//! Low-level `fc::raw` binary reader and writer for Spring snapshot payloads.

use crate::error::SnapshotError;

/// Consensus `MAX_SIZE_OF_BYTE_ARRAYS` (20 MiB, Spring `config.hpp:93`).
pub const MAX_SIZE_OF_BYTE_ARRAYS: usize = 20 * 1024 * 1024;

/// Borrowed binary cursor implementing Spring `fc::raw::unpack` semantics.
#[derive(Debug, Clone)]
pub struct BinReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> BinReader<'a> {
    /// Creates a new cursor at offset 0 over `buf`.
    #[must_use]
    pub const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    /// Returns the number of unread bytes remaining.
    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    /// Returns `true` when all bytes have been consumed.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.pos >= self.buf.len()
    }

    /// Returns the current cursor byte offset.
    #[must_use]
    pub const fn position(&self) -> usize {
        self.pos
    }

    /// Reads an exact-length slice, advancing the cursor.
    pub fn read_slice(
        &mut self,
        len: usize,
        context: &'static str,
    ) -> Result<&'a [u8], SnapshotError> {
        let Some(end) = self.pos.checked_add(len) else {
            return Err(SnapshotError::UnexpectedEof { context });
        };
        let Some(slice) = self.buf.get(self.pos..end) else {
            return Err(SnapshotError::UnexpectedEof { context });
        };
        self.pos = end;
        Ok(slice)
    }

    /// Reads a fixed-size byte array.
    pub fn read_array<const N: usize>(
        &mut self,
        context: &'static str,
    ) -> Result<[u8; N], SnapshotError> {
        let slice = self.read_slice(N, context)?;
        let mut out = [0u8; N];
        out.copy_from_slice(slice);
        Ok(out)
    }

    /// Reads one `u8`.
    pub fn read_u8(&mut self, context: &'static str) -> Result<u8, SnapshotError> {
        Ok(self.read_slice(1, context)?[0])
    }

    /// Reads a strict FC boolean (`0` or `1`).
    pub fn read_bool(&mut self, context: &'static str) -> Result<bool, SnapshotError> {
        match self.read_u8(context)? {
            0 => Ok(false),
            1 => Ok(true),
            value => Err(SnapshotError::InvalidBool { value }),
        }
    }

    /// Reads a little-endian `u16`.
    pub fn read_u16(&mut self, context: &'static str) -> Result<u16, SnapshotError> {
        Ok(u16::from_le_bytes(self.read_array::<2>(context)?))
    }

    /// Reads a little-endian `u32`.
    pub fn read_u32(&mut self, context: &'static str) -> Result<u32, SnapshotError> {
        Ok(u32::from_le_bytes(self.read_array::<4>(context)?))
    }

    /// Reads a little-endian `u64`.
    pub fn read_u64(&mut self, context: &'static str) -> Result<u64, SnapshotError> {
        Ok(u64::from_le_bytes(self.read_array::<8>(context)?))
    }

    /// Reads a little-endian `i64`.
    pub fn read_i64(&mut self, context: &'static str) -> Result<i64, SnapshotError> {
        Ok(i64::from_le_bytes(self.read_array::<8>(context)?))
    }

    /// Reads a little-endian `u128`.
    pub fn read_u128(&mut self, context: &'static str) -> Result<u128, SnapshotError> {
        Ok(u128::from_le_bytes(self.read_array::<16>(context)?))
    }

    /// Reads an `fc::unsigned_int` (`varuint32`, lenient 5-byte cutoff matching `fc::raw::unpack`).
    pub fn read_varuint32(&mut self) -> Result<u32, SnapshotError> {
        let mut value = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = self.read_u8("varuint32")?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return u32::try_from(value).map_err(|_| SnapshotError::InvalidVarUint);
            }
            shift += 7;
            if shift >= 35 {
                return Err(SnapshotError::InvalidVarUint);
            }
        }
    }

    /// Reads a length-prefixed byte vector bounded by [`MAX_SIZE_OF_BYTE_ARRAYS`].
    pub fn read_bytes(&mut self, context: &'static str) -> Result<Vec<u8>, SnapshotError> {
        let len = self.read_varuint32()? as usize;
        if len > MAX_SIZE_OF_BYTE_ARRAYS {
            return Err(SnapshotError::ByteArrayTooLarge { len });
        }
        Ok(self.read_slice(len, context)?.to_vec())
    }

    /// Reads a length-prefixed UTF-8 string bounded by [`MAX_SIZE_OF_BYTE_ARRAYS`].
    pub fn read_string(&mut self, context: &'static str) -> Result<String, SnapshotError> {
        let bytes = self.read_bytes(context)?;
        String::from_utf8(bytes).map_err(|_| SnapshotError::InvalidUtf8)
    }

    /// Reads a `std::optional<T>` or `std::shared_ptr<T>` (both pack as `bool + T?`).
    pub fn read_opt<T>(
        &mut self,
        context: &'static str,
        f: impl FnOnce(&mut Self) -> Result<T, SnapshotError>,
    ) -> Result<Option<T>, SnapshotError> {
        if self.read_bool(context)? {
            Ok(Some(f(self)?))
        } else {
            Ok(None)
        }
    }

    /// Reads an `fc::raw` `std::vector<T>` / `std::set<T>` / `flat_set<T>`.
    pub fn read_vec<T>(
        &mut self,
        mut f: impl FnMut(&mut Self) -> Result<T, SnapshotError>,
    ) -> Result<Vec<T>, SnapshotError> {
        let count = self.read_varuint32()? as usize;
        let mut out = Vec::with_capacity(count.min(self.remaining()));
        for _ in 0..count {
            out.push(f(self)?);
        }
        Ok(out)
    }

    /// Reads a Spring `bls_public_key` (`varuint(96) + 96` uncompressed LE affine G1 bytes,
    /// `libfc/include/fc/crypto/bls_public_key.hpp:73-80`).
    pub fn read_bls_public_key(&mut self) -> Result<[u8; 96], SnapshotError> {
        let len = self.read_varuint32()? as usize;
        if len != 96 {
            return Err(SnapshotError::InvalidLength {
                type_name: "bls_public_key",
                expected: 96,
                actual: len,
            });
        }
        self.read_array::<96>("bls_public_key")
    }
}

/// Canonical `fc::raw::pack` byte buffer writer.
#[derive(Debug, Default, Clone)]
pub struct BinWriter {
    buf: Vec<u8>,
}

impl BinWriter {
    /// Creates an empty writer.
    #[must_use]
    pub const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Consumes the writer and returns the packed bytes.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    /// Returns the written bytes so far.
    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    /// Appends raw bytes without a length prefix.
    pub fn write_raw(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Appends one `u8`.
    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    /// Appends a boolean (`0` or `1`).
    pub fn write_bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    /// Appends a little-endian `u16`.
    pub fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Appends a little-endian `u32`.
    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Appends a little-endian `u64`.
    pub fn write_u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Appends a little-endian `i64`.
    pub fn write_i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Appends a little-endian `u128`.
    pub fn write_u128(&mut self, v: u128) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Appends a canonical `fc::unsigned_int` (`varuint32`).
    pub fn write_varuint32(&mut self, mut v: u32) {
        loop {
            let mut byte = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            self.buf.push(byte);
            if v == 0 {
                break;
            }
        }
    }

    /// Appends a length-prefixed byte slice.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_varuint32(u32::try_from(bytes.len()).expect("byte slice fits u32"));
        self.write_raw(bytes);
    }

    /// Appends a length-prefixed UTF-8 string.
    pub fn write_string(&mut self, s: &str) {
        self.write_bytes(s.as_bytes());
    }

    /// Appends an optional value (`bool + T?`, matching `std::optional` and `std::shared_ptr`).
    pub fn write_opt<T>(&mut self, opt: Option<&T>, f: impl FnOnce(&mut Self, &T)) {
        match opt {
            Some(v) => {
                self.write_bool(true);
                f(self, v);
            }
            None => self.write_bool(false),
        }
    }

    /// Appends a length-prefixed slice of elements.
    pub fn write_vec<T>(&mut self, items: &[T], mut f: impl FnMut(&mut Self, &T)) {
        self.write_varuint32(u32::try_from(items.len()).expect("vec len fits u32"));
        for item in items {
            f(self, item);
        }
    }

    /// Appends a Spring `bls_public_key` (`varuint(96) + 96` bytes).
    pub fn write_bls_public_key(&mut self, key: &[u8; 96]) {
        self.write_varuint32(96);
        self.write_raw(key);
    }
}
