//! Typed errors for Spring v8 portable snapshot reading and decoding.

use std::fmt;
use std::io;

/// Error returned while opening, framing, validating, or decoding a portable snapshot.
#[derive(Debug)]
pub enum SnapshotError {
    /// File magic bytes did not match `0x3051_0550`.
    InvalidMagic {
        /// Magic value found at byte offset 0.
        found: u32,
    },
    /// Outer file-format version did not equal `1`.
    UnsupportedFileFormat {
        /// File format version found at byte offset 4.
        found: u32,
    },
    /// Snapshot schema version in `chain_snapshot_header` is not v8
    /// (explicitly rejects Spring 1.0.0 v7 and legacy v1..=6 per `controller.cpp:2398-2402`).
    UnsupportedVersion {
        /// Version integer decoded from `chain_snapshot_header`.
        found: u32,
        /// Human-readable reason explaining why this version is rejected.
        reason: &'static str,
    },
    /// First section was not `eosio::chain::chain_snapshot_header`.
    MissingHeaderSection {
        /// Actual first section name encountered, if any.
        found: Option<String>,
    },
    /// Section header framing violated size/bounds invariants.
    MalformedFraming {
        /// Logical byte offset where the framing error occurred.
        offset: u64,
        /// Diagnostic message.
        detail: String,
    },
    /// Stream ended unexpectedly before completing a field or section.
    UnexpectedEof {
        /// Context describing what was being read.
        context: &'static str,
    },
    /// Boolean byte was neither `0` nor `1`.
    InvalidBool {
        /// Invalid raw byte value.
        value: u8,
    },
    /// `varuint32` exceeded the 5-byte `fc::raw::unpack` limit or overflowed `u32`.
    InvalidVarUint,
    /// Decoded string or section name was not valid UTF-8.
    InvalidUtf8,
    /// Length-prefixed byte array exceeded Spring's `MAX_SIZE_OF_BYTE_ARRAYS` (20 MiB).
    ByteArrayTooLarge {
        /// Decoded byte length.
        len: usize,
    },
    /// Unknown FC `std::variant` tag encountered.
    UnknownVariant {
        /// Variant type name.
        type_name: &'static str,
        /// Out-of-range variant index.
        index: u32,
    },
    /// Fixed-length encoded field (such as 96-byte BLS G1 key) had wrong length.
    InvalidLength {
        /// Type name.
        type_name: &'static str,
        /// Expected byte length.
        expected: usize,
        /// Actual decoded byte length.
        actual: usize,
    },
    /// Unconsumed trailing bytes remained after decoding a section payload.
    TrailingBytes {
        /// Section name.
        section: String,
        /// Number of unconsumed bytes remaining.
        remaining: usize,
    },
    /// Section row count did not match expected structural constraints.
    UnexpectedRowCount {
        /// Section name.
        section: &'static str,
        /// Expected row count.
        expected: u64,
        /// Actual row count in section header.
        actual: u64,
    },
    /// Underlying I/O or decompression failure.
    Io(io::Error),
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic { found } => {
                write!(
                    f,
                    "invalid snapshot magic 0x{found:08x} (expected 0x30510550)"
                )
            }
            Self::UnsupportedFileFormat { found } => {
                write!(
                    f,
                    "unsupported snapshot file format version {found} (expected 1)"
                )
            }
            Self::UnsupportedVersion { found, reason } => {
                write!(f, "unsupported snapshot version {found}: {reason}")
            }
            Self::MissingHeaderSection { found } => match found {
                Some(name) => write!(
                    f,
                    "expected first section 'eosio::chain::chain_snapshot_header', found '{name}'"
                ),
                None => write!(
                    f,
                    "snapshot ended before 'eosio::chain::chain_snapshot_header'"
                ),
            },
            Self::MalformedFraming { offset, detail } => {
                write!(f, "malformed snapshot framing at offset {offset}: {detail}")
            }
            Self::UnexpectedEof { context } => {
                write!(f, "unexpected EOF while decoding {context}")
            }
            Self::InvalidBool { value } => {
                write!(f, "invalid fc bool byte {value} (expected 0 or 1)")
            }
            Self::InvalidVarUint => write!(f, "invalid fc varuint encoding"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 bytes in snapshot"),
            Self::ByteArrayTooLarge { len } => {
                write!(f, "byte array length {len} exceeds MAX_SIZE_OF_BYTE_ARRAYS")
            }
            Self::UnknownVariant { type_name, index } => {
                write!(f, "unknown {type_name} variant index {index}")
            }
            Self::InvalidLength {
                type_name,
                expected,
                actual,
            } => write!(
                f,
                "invalid {type_name} length: expected {expected} bytes, got {actual}"
            ),
            Self::TrailingBytes { section, remaining } => {
                write!(
                    f,
                    "section '{section}' had {remaining} trailing bytes after decode"
                )
            }
            Self::UnexpectedRowCount {
                section,
                expected,
                actual,
            } => write!(
                f,
                "section '{section}' expected {expected} rows, header declared {actual}"
            ),
            Self::Io(err) => write!(f, "snapshot I/O error: {err}"),
        }
    }
}

impl std::error::Error for SnapshotError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for SnapshotError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}
