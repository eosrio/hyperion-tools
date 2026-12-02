//! Streaming forward-only Spring v8 portable snapshot reader (`.bin`, `.gz`, `.zst`)
//! and canonical [`SnapshotBuilder`] for synthetic fixtures and testing.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use flate2::read::GzDecoder;
use ruzstd::decoding::{FrameDecoder, StreamingDecoder};

use crate::error::SnapshotError;
use crate::sections::{SnapshotSection, SnapshotVersion};
use crate::types::{
    AccountMetadataRow, AccountRamCorrectionRow, AccountRow, BlockStateDataV8, BlockSummaryRow,
    ChainSnapshotHeader, CodeRow, DynamicGlobalPropertyRow, GeneratedTransactionRow,
    GlobalPropertyRow, Index64Row, Index128Row, Index256Row, IndexDoubleRow, IndexLongDoubleRow,
    KeyValueRow, PermissionLinkRow, PermissionRow, ProtocolStateRow, ResourceLimitsConfigRow,
    ResourceLimitsRow, ResourceLimitsStateRow, ResourceUsageRow, SectionData, TableIdRow,
    TransactionRow, decode_chunked_contract_rows, encode_chunked_contract_rows,
};
use crate::wire::{BinReader, BinWriter};

/// Antelope portable snapshot magic (`0x30510550`, little-endian).
pub const MAGIC: u32 = 0x3051_0550;

/// Portable snapshot outer file format version (`1`).
pub const FILE_FORMAT_VERSION: u32 = 1;

const SKIP_BUF_LEN: usize = 64 * 1024;

/// Parsed metadata for one portable snapshot section frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionHeader {
    /// Raw NUL-terminated section name from the snapshot frame.
    pub name: String,
    /// Recognized Spring v8 section variant, if known.
    pub kind: Option<SnapshotSection>,
    /// Row count declared in the section header.
    pub rows: u64,
    /// Payload byte length following the NUL-terminated section name.
    pub payload_len: u64,
    /// Logical byte offset where this section's payload begins.
    pub payload_offset: u64,
}

/// Pure-Rust forward-only streaming reader for Spring v8 portable snapshots.
///
/// Works over any `std::io::Read` source: raw `.bin` files, in-memory byte buffers,
/// `.bin.gz` streams ([`Self::from_gzip`]), or `.bin.zst` streams ([`Self::from_zstd`]).
pub struct SnapshotStream<R: Read> {
    reader: R,
    pos: u64,
    version: SnapshotVersion,
    eof: bool,
    skip_scratch: Vec<u8>,
}

impl<R: Read> SnapshotStream<R> {
    /// Opens a streaming Spring v8 snapshot over `reader`, immediately verifying the
    /// file magic, file-format version, and `chain_snapshot_header` (`SnapshotVersion::V8`).
    ///
    /// Rejects snapshot version `<= 7` (including Spring 1.0.0 v7) with
    /// [`SnapshotError::UnsupportedVersion`].
    pub fn new(reader: R) -> Result<Self, SnapshotError> {
        let mut this = Self {
            reader,
            pos: 0,
            version: SnapshotVersion::V8,
            eof: false,
            skip_scratch: vec![0u8; SKIP_BUF_LEN],
        };

        let magic = this.read_u32_exact("snapshot magic")?;
        if magic != MAGIC {
            return Err(SnapshotError::InvalidMagic { found: magic });
        }
        let file_fmt = this.read_u32_exact("file format version")?;
        if file_fmt != FILE_FORMAT_VERSION {
            return Err(SnapshotError::UnsupportedFileFormat { found: file_fmt });
        }

        // First section MUST be `eosio::chain::chain_snapshot_header`.
        let header = this
            .next_section_header()?
            .ok_or(SnapshotError::MissingHeaderSection { found: None })?;
        if header.kind != Some(SnapshotSection::ChainSnapshotHeader) {
            return Err(SnapshotError::MissingHeaderSection {
                found: Some(header.name),
            });
        }
        let payload = this.read_section_bytes(&header)?;
        let mut br = BinReader::new(&payload);
        let snap_hdr = ChainSnapshotHeader::decode(&mut br)?;
        if !br.is_empty() {
            return Err(SnapshotError::TrailingBytes {
                section: header.name,
                remaining: br.remaining(),
            });
        }
        this.version = SnapshotVersion::from_u32(snap_hdr.version)?;
        Ok(this)
    }

    /// Returns the validated [`SnapshotVersion`] (`SnapshotVersion::V8`).
    #[must_use]
    pub const fn version(&self) -> SnapshotVersion {
        self.version
    }

    /// Returns the current logical uncompressed byte offset in the snapshot stream.
    #[must_use]
    pub const fn position(&self) -> u64 {
        self.pos
    }

    /// Reads the next section frame header, or returns `Ok(None)` at the end-of-file
    /// marker (`0xFFFF_FFFF_FFFF_FFFF`).
    ///
    /// After receiving `Some(header)`, the caller MUST consume the section's payload
    /// via [`Self::read_section_bytes`], [`Self::decode_section`], or [`Self::skip_section`]
    /// before calling `next_section_header()` again.
    pub fn next_section_header(&mut self) -> Result<Option<SectionHeader>, SnapshotError> {
        if self.eof {
            return Ok(None);
        }
        let frame_start = self.pos;
        let size = self.read_u64_exact("section size")?;
        if size == u64::MAX {
            self.eof = true;
            return Ok(None);
        }
        if size < 8 {
            return Err(SnapshotError::MalformedFraming {
                offset: frame_start,
                detail: format!("section size {size} < 8 (cannot hold row_count)"),
            });
        }
        let rows = self.read_u64_exact("section row_count")?;
        let name = self.read_cstr_bounded(frame_start, size - 8)?;
        let header_bytes = 8u64 + name.len() as u64 + 1;
        if size < header_bytes {
            return Err(SnapshotError::MalformedFraming {
                offset: frame_start,
                detail: format!("section '{name}' size {size} < header {header_bytes}"),
            });
        }
        let payload_len = size - header_bytes;
        let kind = SnapshotSection::from_section_name(&name);
        Ok(Some(SectionHeader {
            name,
            kind,
            rows,
            payload_len,
            payload_offset: self.pos,
        }))
    }

    /// Skips a section's payload bytes without allocating memory for its contents.
    pub fn skip_section(&mut self, header: &SectionHeader) -> Result<(), SnapshotError> {
        let mut remaining = header.payload_len;
        while remaining > 0 {
            let chunk = remaining.min(self.skip_scratch.len() as u64) as usize;
            match self.reader.read_exact(&mut self.skip_scratch[..chunk]) {
                Ok(()) => self.pos += chunk as u64,
                Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => {
                    return Err(SnapshotError::UnexpectedEof {
                        context: "skip section payload",
                    });
                }
                Err(err) => return Err(SnapshotError::Io(err)),
            }
            remaining -= chunk as u64;
        }
        Ok(())
    }

    /// Reads the raw payload bytes of `header`.
    pub fn read_section_bytes(&mut self, header: &SectionHeader) -> Result<Vec<u8>, SnapshotError> {
        let len =
            usize::try_from(header.payload_len).map_err(|_| SnapshotError::MalformedFraming {
                offset: header.payload_offset,
                detail: format!(
                    "section '{}' payload length {} overflows usize",
                    header.name, header.payload_len
                ),
            })?;
        let mut buf = vec![0u8; len];
        self.read_exact_buf(&mut buf, "section payload")?;
        Ok(buf)
    }

    /// Reads and decodes a section's payload into a typed [`SectionData`] covering
    /// all 25 Spring v8 snapshot sections.
    pub fn decode_section(&mut self, header: &SectionHeader) -> Result<SectionData, SnapshotError> {
        let payload = self.read_section_bytes(header)?;
        decode_section_payload(header, &payload)
    }

    /// Streams directly to `eosio::chain::code_object` (skipping all unrelated sections
    /// without allocating their payloads) and invokes `f` on every decoded [`CodeRow`].
    ///
    /// Designed to power Spike 1 (`bytecode-census`) with minimal memory footprint.
    pub fn for_each_code_object(
        &mut self,
        mut f: impl FnMut(CodeRow) -> Result<(), SnapshotError>,
    ) -> Result<u64, SnapshotError> {
        let mut count = 0u64;
        while let Some(header) = self.next_section_header()? {
            if header.kind == Some(SnapshotSection::Code) {
                let payload = self.read_section_bytes(&header)?;
                let mut r = BinReader::new(&payload);
                for _ in 0..header.rows {
                    let row = CodeRow::decode(&mut r)?;
                    f(row)?;
                    count += 1;
                }
                if !r.is_empty() {
                    return Err(SnapshotError::TrailingBytes {
                        section: header.name,
                        remaining: r.remaining(),
                    });
                }
            } else {
                self.skip_section(&header)?;
            }
        }
        Ok(count)
    }

    fn read_exact_buf(
        &mut self,
        buf: &mut [u8],
        context: &'static str,
    ) -> Result<(), SnapshotError> {
        match self.reader.read_exact(buf) {
            Ok(()) => {
                self.pos += buf.len() as u64;
                Ok(())
            }
            Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => {
                Err(SnapshotError::UnexpectedEof { context })
            }
            Err(err) => Err(SnapshotError::Io(err)),
        }
    }

    fn read_u32_exact(&mut self, context: &'static str) -> Result<u32, SnapshotError> {
        let mut b = [0u8; 4];
        self.read_exact_buf(&mut b, context)?;
        Ok(u32::from_le_bytes(b))
    }

    fn read_u64_exact(&mut self, context: &'static str) -> Result<u64, SnapshotError> {
        let mut b = [0u8; 8];
        self.read_exact_buf(&mut b, context)?;
        Ok(u64::from_le_bytes(b))
    }

    fn read_cstr_bounded(
        &mut self,
        frame_start: u64,
        max_bytes: u64,
    ) -> Result<String, SnapshotError> {
        let cap = max_bytes.min(512) as usize;
        let mut bytes = Vec::with_capacity(cap);
        let mut read = 0u64;
        loop {
            if read >= max_bytes {
                return Err(SnapshotError::MalformedFraming {
                    offset: frame_start,
                    detail: "unterminated section name exceeded declared section size".to_owned(),
                });
            }
            let mut b = [0u8; 1];
            self.read_exact_buf(&mut b, "section name")?;
            read += 1;
            if b[0] == 0 {
                break;
            }
            bytes.push(b[0]);
        }
        String::from_utf8(bytes).map_err(|_| SnapshotError::InvalidUtf8)
    }
}

impl<R: Read> SnapshotStream<GzDecoder<R>> {
    /// Opens a streaming Spring v8 snapshot from a gzip-compressed `.bin.gz` reader.
    pub fn from_gzip(reader: R) -> Result<Self, SnapshotError> {
        Self::new(GzDecoder::new(reader))
    }
}

impl<R: Read> SnapshotStream<StreamingDecoder<R, FrameDecoder>> {
    /// Opens a streaming Spring v8 snapshot from a zstd-compressed `.bin.zst` reader.
    pub fn from_zstd(reader: R) -> Result<Self, SnapshotError> {
        let dec = StreamingDecoder::new(reader).map_err(|e| {
            SnapshotError::Io(io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
        })?;
        Self::new(dec)
    }
}

impl SnapshotStream<Box<dyn Read>> {
    /// Opens a Spring v8 portable snapshot from a filesystem path, automatically
    /// selecting raw `.bin`, gzip (`.gz`), or zstd (`.zst`) streaming decompression
    /// based on the file extension.
    pub fn open_path(path: impl AsRef<Path>) -> Result<Self, SnapshotError> {
        let path = path.as_ref();
        let file = BufReader::with_capacity(256 * 1024, File::open(path)?);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let boxed: Box<dyn Read> = match ext.as_str() {
            "gz" | "gzip" => Box::new(GzDecoder::new(file)),
            "zst" | "zstd" => {
                let dec = StreamingDecoder::new(file).map_err(|e| {
                    SnapshotError::Io(io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
                })?;
                Box::new(dec)
            }
            _ => Box::new(file),
        };
        Self::new(boxed)
    }
}

/// Decodes a single section's raw payload bytes according to its [`SectionHeader`].
pub fn decode_section_payload(
    header: &SectionHeader,
    payload: &[u8],
) -> Result<SectionData, SnapshotError> {
    let mut r = BinReader::new(payload);
    let data = match header.kind {
        Some(SnapshotSection::ChainSnapshotHeader) => {
            expect_singleton("eosio::chain::chain_snapshot_header", header.rows)?;
            SectionData::ChainSnapshotHeader(ChainSnapshotHeader::decode(&mut r)?)
        }
        Some(SnapshotSection::BlockState) => {
            expect_singleton("eosio::chain::block_state", header.rows)?;
            SectionData::BlockState(Box::new(BlockStateDataV8::decode(&mut r)?))
        }
        Some(SnapshotSection::Account) => {
            SectionData::Account(decode_n_rows(&mut r, header.rows, AccountRow::decode)?)
        }
        Some(SnapshotSection::AccountMetadata) => SectionData::AccountMetadata(decode_n_rows(
            &mut r,
            header.rows,
            AccountMetadataRow::decode,
        )?),
        Some(SnapshotSection::AccountRamCorrection) => SectionData::AccountRamCorrection(
            decode_n_rows(&mut r, header.rows, AccountRamCorrectionRow::decode)?,
        ),
        Some(SnapshotSection::GlobalProperty) => {
            expect_singleton("eosio::chain::global_property_object", header.rows)?;
            SectionData::GlobalProperty(GlobalPropertyRow::decode(&mut r)?)
        }
        Some(SnapshotSection::ProtocolState) => {
            expect_singleton("eosio::chain::protocol_state_object", header.rows)?;
            SectionData::ProtocolState(ProtocolStateRow::decode(&mut r)?)
        }
        Some(SnapshotSection::DynamicGlobalProperty) => {
            expect_singleton("eosio::chain::dynamic_global_property_object", header.rows)?;
            SectionData::DynamicGlobalProperty(DynamicGlobalPropertyRow::decode(&mut r)?)
        }
        Some(SnapshotSection::BlockSummary) => {
            SectionData::BlockSummary(decode_n_rows(&mut r, header.rows, BlockSummaryRow::decode)?)
        }
        Some(SnapshotSection::Transaction) => {
            SectionData::Transaction(decode_n_rows(&mut r, header.rows, TransactionRow::decode)?)
        }
        Some(SnapshotSection::GeneratedTransaction) => SectionData::GeneratedTransaction(
            decode_n_rows(&mut r, header.rows, GeneratedTransactionRow::decode)?,
        ),
        Some(SnapshotSection::TableId) => {
            SectionData::TableId(decode_n_rows(&mut r, header.rows, TableIdRow::decode)?)
        }
        Some(SnapshotSection::Code) => {
            SectionData::Code(decode_n_rows(&mut r, header.rows, CodeRow::decode)?)
        }
        Some(SnapshotSection::KeyValue) => {
            let rows = decode_chunked_contract_rows(&mut r, |r, table_id| {
                Ok(KeyValueRow {
                    table_id,
                    primary_key: r.read_u64("key_value.primary_key")?,
                    payer: r.read_u64("key_value.payer")?,
                    value: r.read_bytes("key_value.value")?,
                })
            })?;
            SectionData::KeyValue(rows)
        }
        Some(SnapshotSection::Index64) => {
            let rows = decode_chunked_contract_rows(&mut r, |r, table_id| {
                Ok(Index64Row {
                    table_id,
                    primary_key: r.read_u64("index64.primary_key")?,
                    payer: r.read_u64("index64.payer")?,
                    secondary_key: r.read_u64("index64.secondary_key")?,
                })
            })?;
            SectionData::Index64(rows)
        }
        Some(SnapshotSection::Index128) => {
            let rows = decode_chunked_contract_rows(&mut r, |r, table_id| {
                Ok(Index128Row {
                    table_id,
                    primary_key: r.read_u64("index128.primary_key")?,
                    payer: r.read_u64("index128.payer")?,
                    secondary_key: r.read_u128("index128.secondary_key")?,
                })
            })?;
            SectionData::Index128(rows)
        }
        Some(SnapshotSection::Index256) => {
            let rows = decode_chunked_contract_rows(&mut r, |r, table_id| {
                let primary_key = r.read_u64("index256.primary_key")?;
                let payer = r.read_u64("index256.payer")?;
                let lo = r.read_u128("index256.secondary_key[0]")?;
                let hi = r.read_u128("index256.secondary_key[1]")?;
                Ok(Index256Row {
                    table_id,
                    primary_key,
                    payer,
                    secondary_key: [lo, hi],
                })
            })?;
            SectionData::Index256(rows)
        }
        Some(SnapshotSection::IndexDouble) => {
            let rows = decode_chunked_contract_rows(&mut r, |r, table_id| {
                Ok(IndexDoubleRow {
                    table_id,
                    primary_key: r.read_u64("index_double.primary_key")?,
                    payer: r.read_u64("index_double.payer")?,
                    secondary_key_bits: r.read_u64("index_double.secondary_key")?,
                })
            })?;
            SectionData::IndexDouble(rows)
        }
        Some(SnapshotSection::IndexLongDouble) => {
            let rows = decode_chunked_contract_rows(&mut r, |r, table_id| {
                Ok(IndexLongDoubleRow {
                    table_id,
                    primary_key: r.read_u64("index_long_double.primary_key")?,
                    payer: r.read_u64("index_long_double.payer")?,
                    secondary_key_bits: r.read_array::<16>("index_long_double.secondary_key")?,
                })
            })?;
            SectionData::IndexLongDouble(rows)
        }
        Some(SnapshotSection::Permission) => {
            SectionData::Permission(decode_n_rows(&mut r, header.rows, PermissionRow::decode)?)
        }
        Some(SnapshotSection::PermissionLink) => SectionData::PermissionLink(decode_n_rows(
            &mut r,
            header.rows,
            PermissionLinkRow::decode,
        )?),
        Some(SnapshotSection::ResourceLimits) => SectionData::ResourceLimits(decode_n_rows(
            &mut r,
            header.rows,
            ResourceLimitsRow::decode,
        )?),
        Some(SnapshotSection::ResourceUsage) => SectionData::ResourceUsage(decode_n_rows(
            &mut r,
            header.rows,
            ResourceUsageRow::decode,
        )?),
        Some(SnapshotSection::ResourceLimitsState) => {
            expect_singleton(
                "eosio::chain::resource_limits::resource_limits_state_object",
                header.rows,
            )?;
            SectionData::ResourceLimitsState(ResourceLimitsStateRow::decode(&mut r)?)
        }
        Some(SnapshotSection::ResourceLimitsConfig) => {
            expect_singleton(
                "eosio::chain::resource_limits::resource_limits_config_object",
                header.rows,
            )?;
            SectionData::ResourceLimitsConfig(ResourceLimitsConfigRow::decode(&mut r)?)
        }
        None => {
            return Ok(SectionData::Unknown {
                name: header.name.clone(),
                rows: header.rows,
                raw: payload.to_vec(),
            });
        }
    };

    if !r.is_empty() {
        return Err(SnapshotError::TrailingBytes {
            section: header.name.clone(),
            remaining: r.remaining(),
        });
    }
    Ok(data)
}

fn expect_singleton(section: &'static str, rows: u64) -> Result<(), SnapshotError> {
    if rows != 1 {
        return Err(SnapshotError::UnexpectedRowCount {
            section,
            expected: 1,
            actual: rows,
        });
    }
    Ok(())
}

fn decode_n_rows<T>(
    r: &mut BinReader<'_>,
    rows: u64,
    mut decode: impl FnMut(&mut BinReader<'_>) -> Result<T, SnapshotError>,
) -> Result<Vec<T>, SnapshotError> {
    let cap = usize::try_from(rows).unwrap_or(0).min(r.remaining());
    let mut out = Vec::with_capacity(cap);
    for _ in 0..rows {
        out.push(decode(r)?);
    }
    Ok(out)
}

/// Canonical Spring portable snapshot builder (writes valid v8 snapshot streams
/// as well as arbitrary-version streams for negative testing).
#[derive(Debug, Clone)]
pub struct SnapshotBuilder {
    buf: Vec<u8>,
}

impl SnapshotBuilder {
    /// Starts a new snapshot stream with standard magic, file format version 1,
    /// and a `chain_snapshot_header` carrying `version`.
    #[must_use]
    pub fn with_version(version: u32) -> Self {
        let mut buf = Vec::new();
        buf.extend_from_slice(&MAGIC.to_le_bytes());
        buf.extend_from_slice(&FILE_FORMAT_VERSION.to_le_bytes());
        let mut builder = Self { buf };
        let mut w = BinWriter::new();
        ChainSnapshotHeader { version }.encode(&mut w);
        builder.push_raw_section(
            SnapshotSection::ChainSnapshotHeader.section_name(),
            1,
            w.as_slice(),
        );
        builder
    }

    /// Starts a canonical Spring v8 snapshot stream.
    #[must_use]
    pub fn v8() -> Self {
        Self::with_version(SnapshotVersion::V8.as_u32())
    }

    /// Appends one raw framed section (`size | row_count | cstr name | payload`).
    pub fn push_raw_section(&mut self, name: &str, rows: u64, payload: &[u8]) {
        let size = 8u64 + name.len() as u64 + 1 + payload.len() as u64;
        self.buf.extend_from_slice(&size.to_le_bytes());
        self.buf.extend_from_slice(&rows.to_le_bytes());
        self.buf.extend_from_slice(name.as_bytes());
        self.buf.push(0);
        self.buf.extend_from_slice(payload);
    }

    /// Appends any typed [`SectionData`] using exact Spring v8 encoding.
    pub fn push_section(&mut self, section: &SectionData) {
        let mut w = BinWriter::new();
        match section {
            SectionData::ChainSnapshotHeader(v) => {
                v.encode(&mut w);
                self.push_raw_section(
                    SnapshotSection::ChainSnapshotHeader.section_name(),
                    1,
                    w.as_slice(),
                );
            }
            SectionData::BlockState(v) => {
                v.encode(&mut w);
                self.push_raw_section(SnapshotSection::BlockState.section_name(), 1, w.as_slice());
            }
            SectionData::Account(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::Account.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::AccountMetadata(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::AccountMetadata.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::AccountRamCorrection(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::AccountRamCorrection.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::GlobalProperty(v) => {
                v.encode(&mut w);
                self.push_raw_section(
                    SnapshotSection::GlobalProperty.section_name(),
                    1,
                    w.as_slice(),
                );
            }
            SectionData::ProtocolState(v) => {
                v.encode(&mut w);
                self.push_raw_section(
                    SnapshotSection::ProtocolState.section_name(),
                    1,
                    w.as_slice(),
                );
            }
            SectionData::DynamicGlobalProperty(v) => {
                v.encode(&mut w);
                self.push_raw_section(
                    SnapshotSection::DynamicGlobalProperty.section_name(),
                    1,
                    w.as_slice(),
                );
            }
            SectionData::BlockSummary(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::BlockSummary.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::Transaction(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::Transaction.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::GeneratedTransaction(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::GeneratedTransaction.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::TableId(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::TableId.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::Code(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::Code.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::KeyValue(rows) => {
                let (cnt, bytes) = encode_chunked_contract_rows(
                    rows,
                    |r| r.table_id,
                    |w, r| {
                        w.write_u64(r.primary_key);
                        w.write_u64(r.payer);
                        w.write_bytes(&r.value);
                    },
                );
                self.push_raw_section(SnapshotSection::KeyValue.section_name(), cnt, &bytes);
            }
            SectionData::Index64(rows) => {
                let (cnt, bytes) = encode_chunked_contract_rows(
                    rows,
                    |r| r.table_id,
                    |w, r| {
                        w.write_u64(r.primary_key);
                        w.write_u64(r.payer);
                        w.write_u64(r.secondary_key);
                    },
                );
                self.push_raw_section(SnapshotSection::Index64.section_name(), cnt, &bytes);
            }
            SectionData::Index128(rows) => {
                let (cnt, bytes) = encode_chunked_contract_rows(
                    rows,
                    |r| r.table_id,
                    |w, r| {
                        w.write_u64(r.primary_key);
                        w.write_u64(r.payer);
                        w.write_u128(r.secondary_key);
                    },
                );
                self.push_raw_section(SnapshotSection::Index128.section_name(), cnt, &bytes);
            }
            SectionData::Index256(rows) => {
                let (cnt, bytes) = encode_chunked_contract_rows(
                    rows,
                    |r| r.table_id,
                    |w, r| {
                        w.write_u64(r.primary_key);
                        w.write_u64(r.payer);
                        w.write_u128(r.secondary_key[0]);
                        w.write_u128(r.secondary_key[1]);
                    },
                );
                self.push_raw_section(SnapshotSection::Index256.section_name(), cnt, &bytes);
            }
            SectionData::IndexDouble(rows) => {
                let (cnt, bytes) = encode_chunked_contract_rows(
                    rows,
                    |r| r.table_id,
                    |w, r| {
                        w.write_u64(r.primary_key);
                        w.write_u64(r.payer);
                        w.write_u64(r.secondary_key_bits);
                    },
                );
                self.push_raw_section(SnapshotSection::IndexDouble.section_name(), cnt, &bytes);
            }
            SectionData::IndexLongDouble(rows) => {
                let (cnt, bytes) = encode_chunked_contract_rows(
                    rows,
                    |r| r.table_id,
                    |w, r| {
                        w.write_u64(r.primary_key);
                        w.write_u64(r.payer);
                        w.write_raw(&r.secondary_key_bits);
                    },
                );
                self.push_raw_section(SnapshotSection::IndexLongDouble.section_name(), cnt, &bytes);
            }
            SectionData::Permission(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::Permission.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::PermissionLink(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::PermissionLink.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::ResourceLimits(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::ResourceLimits.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::ResourceUsage(rows) => {
                for r in rows {
                    r.encode(&mut w);
                }
                self.push_raw_section(
                    SnapshotSection::ResourceUsage.section_name(),
                    rows.len() as u64,
                    w.as_slice(),
                );
            }
            SectionData::ResourceLimitsState(v) => {
                v.encode(&mut w);
                self.push_raw_section(
                    SnapshotSection::ResourceLimitsState.section_name(),
                    1,
                    w.as_slice(),
                );
            }
            SectionData::ResourceLimitsConfig(v) => {
                v.encode(&mut w);
                self.push_raw_section(
                    SnapshotSection::ResourceLimitsConfig.section_name(),
                    1,
                    w.as_slice(),
                );
            }
            SectionData::Unknown { name, rows, raw } => {
                self.push_raw_section(name, *rows, raw);
            }
        }
    }

    /// Terminates the snapshot with the `u64::MAX` end-of-file marker and returns the bytes.
    #[must_use]
    pub fn finish(mut self) -> Vec<u8> {
        self.buf.extend_from_slice(&u64::MAX.to_le_bytes());
        self.buf
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;
    use crate::types::{
        ActivatedProtocolFeature, Authority, BlockHeader, BlockRef, BlockSigningAuthority,
        BlockStateV8, ChainConfig, ElasticLimitParameters, FinalityCore, FinalizerAuthority,
        FinalizerPolicy, IncrementalMerkleTree, KeyWeight, PermissionLevel, PermissionLevelWeight,
        ProducerAuthority, ProducerAuthoritySchedule, ProposerPolicy, PublicKey, QcLink, Ratio,
        UsageAccumulator, ValidState, WaitWeight, WasmConfig,
    };

    fn sample_v8_sections() -> Vec<SectionData> {
        let mut block_id = [0xaa; 32];
        block_id[..4].copy_from_slice(&42_000u32.to_be_bytes());
        let fin_pol = FinalizerPolicy {
            generation: 3,
            threshold: 15,
            finalizers: vec![FinalizerAuthority {
                description: "fin-1".to_owned(),
                weight: 15,
                public_key: [0x11; 96],
            }],
        };
        let prop_pol = ProposerPolicy {
            proposal_time: 123_456,
            proposer_schedule: ProducerAuthoritySchedule {
                version: 7,
                producers: vec![ProducerAuthority {
                    producer_name: 0x5530_ea00_0000_0000,
                    authority: BlockSigningAuthority::V0 {
                        threshold: 1,
                        keys: vec![KeyWeight {
                            key: PublicKey::K1([0x02; 33]),
                            weight: 1,
                        }],
                    },
                }],
            },
        };
        let block_state = BlockStateDataV8 {
            legacy: None,
            savanna: Some(BlockStateV8 {
                block_id,
                header: BlockHeader {
                    timestamp: 123_456,
                    producer: 0x5530_ea00_0000_0000,
                    confirmed: 0,
                    previous: [0x99; 32],
                    transaction_mroot: [0x12; 32],
                    action_mroot: [0x34; 32],
                    schedule_version: 1 << 31,
                    new_producers: None,
                    header_extensions: vec![],
                },
                activated_protocol_features: Some(vec![[0xfe; 32]]),
                core: FinalityCore {
                    links: vec![QcLink {
                        source_block_num: 42_000,
                        target_block_num: 41_999,
                        is_link_strong: true,
                    }],
                    refs: vec![BlockRef {
                        block_id: [0x99; 32],
                        timestamp: 123_455,
                        finality_digest: [0x55; 32],
                        active_policy_generation: 3,
                        pending_policy_generation: 3,
                    }],
                    genesis_timestamp: 100_000,
                },
                active_finalizer_policy: Some(fin_pol.clone()),
                active_proposer_policy: Some(prop_pol.clone()),
                latest_proposed_proposer_policy: Some(prop_pol.clone()),
                latest_pending_proposer_policy: Some(prop_pol),
                proposed_finalizer_policies: vec![(41_990, Some(fin_pol.clone()))],
                pending_finalizer_policy: Some((41_995, Some(fin_pol.clone()))),
                latest_qc_claim_block_active_finalizer_policy: Some(fin_pol),
                finalizer_policy_generation: 3,
                last_pending_finalizer_policy_digest: [0x77; 32],
                last_pending_finalizer_policy_start_timestamp: 123_400,
                valid: Some(ValidState {
                    validation_tree: IncrementalMerkleTree {
                        mask: 1,
                        trees: vec![[0x88; 32]],
                    },
                    validation_mroots: vec![[0x88; 32]],
                }),
            }),
        };

        vec![
            SectionData::BlockState(Box::new(block_state)),
            SectionData::Account(vec![AccountRow {
                name: 0x5530_ea00_0000_0000,
                creation_date: 1,
                abi: vec![0x0e, 0x65],
            }]),
            SectionData::AccountMetadata(vec![AccountMetadataRow {
                name: 0x5530_ea00_0000_0000,
                recv_sequence: 10,
                auth_sequence: 20,
                code_sequence: 3,
                abi_sequence: 4,
                code_hash: [0xab; 32],
                last_code_update: 999_000,
                flags: 1,
                vm_type: 0,
                vm_version: 0,
            }]),
            SectionData::AccountRamCorrection(vec![AccountRamCorrectionRow {
                name: 0x5530_ea00_0000_0000,
                ram_correction: 512,
            }]),
            SectionData::GlobalProperty(GlobalPropertyRow {
                proposed_schedule_block_num: Some(41_000),
                proposed_schedule: ProducerAuthoritySchedule::default(),
                configuration: ChainConfig {
                    max_block_net_usage: 1_048_576,
                    max_action_return_value_size: 256,
                    ..ChainConfig::default()
                },
                chain_id: [0xac; 32],
                wasm_configuration: WasmConfig {
                    max_pages: 528,
                    max_call_depth: 251,
                    ..WasmConfig::default()
                },
            }),
            SectionData::ProtocolState(ProtocolStateRow {
                activated_protocol_features: vec![ActivatedProtocolFeature {
                    feature_digest: [0xdd; 32],
                    activation_block_num: 100,
                }],
                preactivated_protocol_features: vec![[0xee; 32]],
                whitelisted_intrinsics: vec!["eosio_assert".to_owned()],
                num_supported_key_types: 3,
            }),
            SectionData::DynamicGlobalProperty(DynamicGlobalPropertyRow {
                global_action_sequence: 9_876_543,
            }),
            SectionData::BlockSummary(vec![BlockSummaryRow { block_id }]),
            SectionData::Transaction(vec![TransactionRow {
                expiration: 1_700_000_000,
                trx_id: [0x22; 32],
            }]),
            SectionData::GeneratedTransaction(vec![GeneratedTransactionRow {
                trx_id: [0x33; 32],
                sender: 1,
                sender_id: 99,
                payer: 2,
                delay_until: 1_000,
                expiration: 2_000,
                published: 500,
                packed_trx: vec![1, 2, 3],
            }]),
            SectionData::TableId(vec![TableIdRow {
                code: 0x5530_ea03_3482_a600,
                scope: 1,
                table: 2,
                payer: 3,
                count: 6,
            }]),
            SectionData::Code(vec![CodeRow {
                code_hash: [0xab; 32],
                code: b"\0asm\x01\x00\x00\x00".to_vec(),
                code_ref_count: 2,
                first_block_used: 55,
                vm_type: 0,
                vm_version: 0,
            }]),
            SectionData::KeyValue(vec![KeyValueRow {
                table_id: 0,
                primary_key: 7,
                payer: 3,
                value: vec![9, 8, 7],
            }]),
            SectionData::Index64(vec![Index64Row {
                table_id: 0,
                primary_key: 7,
                payer: 3,
                secondary_key: 42,
            }]),
            SectionData::Index128(vec![Index128Row {
                table_id: 0,
                primary_key: 7,
                payer: 3,
                secondary_key: 0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00,
            }]),
            SectionData::Index256(vec![Index256Row {
                table_id: 0,
                primary_key: 7,
                payer: 3,
                secondary_key: [0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10, 0xdead_beef],
            }]),
            SectionData::IndexDouble(vec![IndexDoubleRow {
                table_id: 0,
                primary_key: 7,
                payer: 3,
                secondary_key_bits: 0x8000_0000_0000_0000, // -0.0 preserved verbatim
            }]),
            SectionData::IndexLongDouble(vec![IndexLongDoubleRow {
                table_id: 0,
                primary_key: 7,
                payer: 3,
                secondary_key_bits: [0x40; 16],
            }]),
            SectionData::Permission(vec![PermissionRow {
                parent: 0,
                owner: 0x5530_ea00_0000_0000,
                name: 0x3232_8000_0000_0000,
                last_updated: 1_000_000,
                last_used: 2_000_000,
                auth: Authority {
                    threshold: 1,
                    keys: vec![KeyWeight {
                        key: PublicKey::WebAuthn {
                            point: [0x03; 33],
                            user_presence: 1,
                            rpid: "example.org".to_owned(),
                        },
                        weight: 1,
                    }],
                    accounts: vec![PermissionLevelWeight {
                        permission: PermissionLevel {
                            actor: 1,
                            permission: 2,
                        },
                        weight: 1,
                    }],
                    waits: vec![WaitWeight {
                        wait_sec: 10,
                        weight: 1,
                    }],
                },
            }]),
            SectionData::PermissionLink(vec![PermissionLinkRow {
                account: 1,
                code: 2,
                message_type: 3,
                required_permission: 4,
            }]),
            SectionData::ResourceLimits(vec![ResourceLimitsRow {
                owner: 1,
                net_weight: 100,
                cpu_weight: 200,
                ram_bytes: -1,
            }]),
            SectionData::ResourceUsage(vec![ResourceUsageRow {
                owner: 1,
                net_usage: UsageAccumulator {
                    last_ordinal: 10,
                    value_ex: 20,
                    consumed: 30,
                },
                cpu_usage: UsageAccumulator {
                    last_ordinal: 11,
                    value_ex: 21,
                    consumed: 31,
                },
                ram_usage: 4096,
            }]),
            SectionData::ResourceLimitsState(ResourceLimitsStateRow {
                average_block_net_usage: UsageAccumulator::default(),
                average_block_cpu_usage: UsageAccumulator::default(),
                pending_net_usage: 0,
                pending_cpu_usage: 0,
                total_net_weight: 1_000,
                total_cpu_weight: 2_000,
                total_ram_bytes: 3_000,
                virtual_net_limit: 4_000,
                virtual_cpu_limit: 5_000,
            }),
            SectionData::ResourceLimitsConfig(ResourceLimitsConfigRow {
                cpu_limit_parameters: ElasticLimitParameters {
                    target: 20_000,
                    max: 200_000,
                    periods: 120,
                    max_multiplier: 1000,
                    contract_rate: Ratio {
                        numerator: 99,
                        denominator: 100,
                    },
                    expand_rate: Ratio {
                        numerator: 1000,
                        denominator: 999,
                    },
                },
                net_limit_parameters: ElasticLimitParameters::default(),
                account_cpu_usage_average_window: 172_800,
                account_net_usage_average_window: 172_800,
            }),
        ]
    }

    #[test]
    fn rejects_snapshot_v7_and_legacy_versions() {
        for bad_ver in [0u32, 1, 2, 3, 4, 5, 6, 7, 9] {
            let bytes = SnapshotBuilder::with_version(bad_ver).finish();
            let err = SnapshotStream::new(Cursor::new(bytes))
                .err()
                .expect("version must be rejected");
            assert!(
                matches!(err, SnapshotError::UnsupportedVersion { found, .. } if found == bad_ver),
                "unexpected error for version {bad_ver}: {err}"
            );
        }
    }

    #[test]
    fn round_trips_all_25_v8_sections_and_extracts_code_objects() {
        assert_eq!(SnapshotSection::ALL.len(), 25);
        let expected_sections = sample_v8_sections();
        // Header + 24 data sections = all 25 Spring v8 sections!
        assert_eq!(1 + expected_sections.len(), 25);

        let mut builder = SnapshotBuilder::v8();
        for section in &expected_sections {
            builder.push_section(section);
        }
        let raw_snapshot = builder.finish();

        // 1. Decode every single section from raw bytes and assert exact equality.
        let mut stream = SnapshotStream::new(Cursor::new(&raw_snapshot)).expect("v8 opens");
        assert_eq!(stream.version(), SnapshotVersion::V8);
        let mut decoded = Vec::new();
        while let Some(header) = stream.next_section_header().expect("header") {
            decoded.push(stream.decode_section(&header).expect("decode section"));
        }
        assert_eq!(decoded, expected_sections);

        // Verify critical fields preserved (previously dropped by snapshot-load or SHiP).
        if let SectionData::BlockState(bs) = &decoded[0] {
            assert_eq!(bs.block_num(), Some(42_000));
            assert!(
                bs.savanna
                    .as_ref()
                    .unwrap()
                    .latest_qc_claim_block_active_finalizer_policy
                    .is_some()
            );
        } else {
            panic!("expected BlockState at index 0");
        }
        if let SectionData::Permission(perms) = &decoded[18] {
            assert_eq!(perms[0].usage().last_used, 2_000_000);
        } else {
            panic!("expected Permission at index 18");
        }

        // 2. Stream directly to `code_object` over gzip (testing streaming decompression + skip).
        let mut gz_enc = GzEncoder::new(Vec::new(), Compression::fast());
        gz_enc.write_all(&raw_snapshot).unwrap();
        let gz_bytes = gz_enc.finish().unwrap();

        let mut gz_stream = SnapshotStream::from_gzip(Cursor::new(gz_bytes)).expect("gz opens");
        let mut extracted_wasms = Vec::new();
        let code_count = gz_stream
            .for_each_code_object(|row| {
                extracted_wasms.push(row);
                Ok(())
            })
            .expect("extract code_object");
        assert_eq!(code_count, 1);
        assert_eq!(extracted_wasms[0].code, b"\0asm\x01\x00\x00\x00");
        assert_eq!(extracted_wasms[0].code_ref_count, 2);
        assert_eq!(extracted_wasms[0].first_block_used, 55);
    }

    #[test]
    fn open_path_supports_raw_and_gzip_and_index256_matches_ship_order() {
        let row = Index256Row {
            table_id: 0,
            primary_key: 1,
            payer: 2,
            secondary_key: [
                0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10,
                0x1112_1314_1516_1718_191a_1b1c_1d1e_1f20,
            ],
        };
        let ship = row.to_ship_bytes();
        assert_eq!(&ship[..4], &[0x01, 0x02, 0x03, 0x04]);
        assert_eq!(&ship[16..20], &[0x11, 0x12, 0x13, 0x14]);

        let mut builder = SnapshotBuilder::v8();
        builder.push_section(&SectionData::Code(vec![CodeRow {
            code_hash: [0xef; 32],
            code: b"\0asm\x01\x00\x00\x00".to_vec(),
            code_ref_count: 1,
            first_block_used: 9,
            vm_type: 0,
            vm_version: 0,
        }]));
        let raw = builder.finish();

        let dir =
            std::env::temp_dir().join(format!("hyperion-snapshot-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bin_path = dir.join("sample.bin");
        let gz_path = dir.join("sample.bin.gz");
        std::fs::write(&bin_path, &raw).unwrap();
        {
            let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(&raw).unwrap();
            std::fs::write(&gz_path, enc.finish().unwrap()).unwrap();
        }

        for path in [&bin_path, &gz_path] {
            let mut s = SnapshotStream::open_path(path).unwrap();
            assert_eq!(s.version(), SnapshotVersion::V8);
            let mut seen = 0u64;
            let count = s
                .for_each_code_object(|c| {
                    assert_eq!(c.code_hash, [0xef; 32]);
                    seen += 1;
                    Ok(())
                })
                .unwrap();
            assert_eq!((count, seen), (1, 1));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn streams_and_opens_zstd_snapshots() {
        let mut builder = SnapshotBuilder::v8();
        builder.push_section(&SectionData::Code(vec![CodeRow {
            code_hash: [0xab; 32],
            code: b"\0asm\x01\x00\x00\x00".to_vec(),
            code_ref_count: 3,
            first_block_used: 77,
            vm_type: 0,
            vm_version: 0,
        }]));
        let raw = builder.finish();
        let zst_bytes = ruzstd::encoding::compress_to_vec(
            raw.as_slice(),
            ruzstd::encoding::CompressionLevel::Fastest,
        );

        // 1. In-memory streaming via SnapshotStream::from_zstd
        let mut mem_stream = SnapshotStream::from_zstd(Cursor::new(&zst_bytes)).expect("zst opens");
        assert_eq!(mem_stream.version(), SnapshotVersion::V8);
        let mut seen = Vec::new();
        let count = mem_stream
            .for_each_code_object(|c| {
                seen.push(c);
                Ok(())
            })
            .expect("extract code_object from zst");
        assert_eq!(count, 1);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].code_hash, [0xab; 32]);
        assert_eq!(seen[0].code_ref_count, 3);
        assert_eq!(seen[0].first_block_used, 77);

        // 2. Filesystem auto-detection via SnapshotStream::open_path (*.bin.zst)
        let dir =
            std::env::temp_dir().join(format!("hyperion-snapshot-zst-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let zst_path = dir.join("sample.bin.zst");
        std::fs::write(&zst_path, &zst_bytes).unwrap();

        let mut file_stream = SnapshotStream::open_path(&zst_path).expect("open_path .zst");
        assert_eq!(file_stream.version(), SnapshotVersion::V8);
        let mut file_seen = 0u64;
        let file_count = file_stream
            .for_each_code_object(|c| {
                assert_eq!(c.code_hash, [0xab; 32]);
                file_seen += 1;
                Ok(())
            })
            .expect("extract code_object from .bin.zst");
        assert_eq!((file_count, file_seen), (1, 1));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
