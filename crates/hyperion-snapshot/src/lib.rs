//! Zero-MongoDB pure-Rust streaming reader and typed decoders for all **25**
//! Antelope Spring v8 portable snapshot sections.
//!
//! Grounded directly in `AntelopeIO/spring` (`libraries/chain/controller.cpp`,
//! `libraries/chain/snapshot.cpp`, `libraries/chain/include/eosio/chain/snapshot_detail.hpp`):
//! - Enforces consensus v8-only mode (`SnapshotVersion::V8`), explicitly rejecting
//!   Spring 1.0.0 v7 (`controller.cpp:2398-2402`) and legacy pre-Savanna versions `<= 6`.
//! - Supports raw `.bin`, streaming `.gz` (`flate2`), and streaming `.zst` (`ruzstd`)
//!   with **zero** database, async runtime, or FFI dependencies.
//! - Decodes all 25 Spring v8 sections including `code_object` (raw WASM bytecode,
//!   `code_hash`, `vm_type`, `vm_version`, `first_block_used`, `code_ref_count`),
//!   `table_id_object` (preserving `payer` and `count`), `permission_object`
//!   (preserving inlined `permission_usage_object::last_used`), `block_summary_object`,
//!   `transaction_object`, `protocol_state_object`, `global_property_object` (including
//!   `wasm_config`), `dynamic_global_property_object`, all 6 contract table/index sections,
//!   all 4 resource-limits sections, and Savanna `block_state` (`snapshot_block_state_data_v8`).

pub mod error;
pub mod reader;
pub mod sections;
pub mod types;
pub mod wire;

pub use error::SnapshotError;
pub use reader::{FILE_FORMAT_VERSION, MAGIC, SectionHeader, SnapshotBuilder, SnapshotStream};
pub use sections::{SnapshotSection, SnapshotVersion};
pub use types::{
    AccountMetadataRow, AccountRamCorrectionRow, AccountRow, ActivatedProtocolFeature, Authority,
    BlockHeader, BlockRef, BlockSigningAuthority, BlockStateDataV8, BlockStateV8, BlockSummaryRow,
    ChainConfig, ChainSnapshotHeader, CodeRow, DynamicGlobalPropertyRow, ElasticLimitParameters,
    Extension, FinalityCore, FinalizerAuthority, FinalizerPolicy, GeneratedTransactionRow,
    GlobalPropertyRow, IncrementalMerkleTree, Index64Row, Index128Row, Index256Row, IndexDoubleRow,
    IndexLongDoubleRow, KeyValueRow, KeyWeight, PermissionLevel, PermissionLevelWeight,
    PermissionLinkRow, PermissionRow, PermissionUsageRow, ProducerAuthority,
    ProducerAuthoritySchedule, ProducerKey, ProducerSchedule, ProtocolStateRow, PublicKey, QcLink,
    Ratio, ResourceLimitsConfigRow, ResourceLimitsRow, ResourceLimitsStateRow, ResourceUsageRow,
    SectionData, TableIdRow, TransactionRow, UsageAccumulator, ValidState, WaitWeight, WasmConfig,
};
pub use wire::{BinReader, BinWriter, MAX_SIZE_OF_BYTE_ARRAYS};
