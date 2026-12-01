//! Spring v8 snapshot version gating and exhaustive 25-section catalog.

use serde::{Deserialize, Serialize};

use crate::error::SnapshotError;

/// Consensus-supported Antelope portable snapshot schema version.
///
/// Mirrors Spring `libraries/chain/controller.cpp:2398-2402`, which explicitly
/// rejects Spring 1.0.0 snapshot v7 due to missing Savanna policy-generation
/// metadata (`latest_qc_claim_block_active_finalizer_policy` and `block_ref`
/// generations, Spring issue #694).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum SnapshotVersion {
    /// Spring 1.0.1+ / 1.2.x / 1.3.x portable snapshot format (`version = 8`).
    V8 = 8,
}

impl SnapshotVersion {
    /// Numeric version constant for Spring v8 snapshots.
    pub const CURRENT: u32 = 8;

    /// Validates a `chain_snapshot_header::version` value, accepting only v8 and
    /// returning a typed [`SnapshotError::UnsupportedVersion`] for `<= 7` or `> 8`.
    pub const fn from_u32(version: u32) -> Result<Self, SnapshotError> {
        match version {
            8 => Ok(Self::V8),
            7 => Err(SnapshotError::UnsupportedVersion {
                found: 7,
                reason: "Spring 1.0.0 snapshot v7 is rejected (missing latest_qc_claim_block_active_finalizer_policy and block_ref generations; controller.cpp:2398-2402)",
            }),
            1..=6 => Err(SnapshotError::UnsupportedVersion {
                found: version,
                reason: "pre-Savanna legacy snapshot versions v1-v6 are unsupported in v8 consensus mode",
            }),
            _ => Err(SnapshotError::UnsupportedVersion {
                found: version,
                reason: "unknown or future snapshot schema version",
            }),
        }
    }

    /// Returns the numeric snapshot schema version (`8`).
    #[must_use]
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

/// All **25** sections written by Spring v8 `controller_impl::add_to_snapshot()`
/// (`libraries/chain/controller.cpp:2314-2341`, `authorization_manager.cpp:107-120`,
/// `resource_limits.cpp:230-245`).
///
/// Note: `permission_usage_object` is NOT emitted as a standalone section in Spring v8;
/// its `last_used` field is inlined into each row of [`SnapshotSection::Permission`]
/// (`snapshot_permission_object`, `authorization_manager.cpp:52-54,83-88`).
/// `database_header_object` is local non-consensus schema metadata and is omitted from snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SnapshotSection {
    /// 1. `eosio::chain::chain_snapshot_header`
    ChainSnapshotHeader,
    /// 2. `eosio::chain::block_state` (`snapshot_block_state_data_v8`)
    BlockState,

    // --- controller_index_set minus database_header_object (11) ---
    /// 3. `eosio::chain::account_object`
    Account,
    /// 4. `eosio::chain::account_metadata_object`
    AccountMetadata,
    /// 5. `eosio::chain::account_ram_correction_object`
    AccountRamCorrection,
    /// 6. `eosio::chain::global_property_object`
    GlobalProperty,
    /// 7. `eosio::chain::protocol_state_object`
    ProtocolState,
    /// 8. `eosio::chain::dynamic_global_property_object`
    DynamicGlobalProperty,
    /// 9. `eosio::chain::block_summary_object`
    BlockSummary,
    /// 10. `eosio::chain::transaction_object`
    Transaction,
    /// 11. `eosio::chain::generated_transaction_object`
    GeneratedTransaction,
    /// 12. `eosio::chain::table_id_object`
    TableId,
    /// 13. `eosio::chain::code_object`
    Code,

    // --- contract_database_index_set (6) ---
    /// 14. `eosio::chain::key_value_object`
    KeyValue,
    /// 15. `eosio::chain::index64_object`
    Index64,
    /// 16. `eosio::chain::index128_object`
    Index128,
    /// 17. `eosio::chain::index256_object`
    Index256,
    /// 18. `eosio::chain::index_double_object`
    IndexDouble,
    /// 19. `eosio::chain::index_long_double_object`
    IndexLongDouble,

    // --- authorization_index_set minus inlined permission_usage_object (2) ---
    /// 20. `eosio::chain::permission_object` (inlines `permission_usage_object::last_used`)
    Permission,
    /// 21. `eosio::chain::permission_link_object`
    PermissionLink,

    // --- resource_index_set (4) ---
    /// 22. `eosio::chain::resource_limits::resource_limits_object`
    ResourceLimits,
    /// 23. `eosio::chain::resource_limits::resource_usage_object`
    ResourceUsage,
    /// 24. `eosio::chain::resource_limits::resource_limits_state_object`
    ResourceLimitsState,
    /// 25. `eosio::chain::resource_limits::resource_limits_config_object`
    ResourceLimitsConfig,
}

impl SnapshotSection {
    /// All 25 Spring v8 snapshot sections in Spring's canonical write order.
    pub const ALL: [Self; 25] = [
        Self::ChainSnapshotHeader,
        Self::BlockState,
        Self::Account,
        Self::AccountMetadata,
        Self::AccountRamCorrection,
        Self::GlobalProperty,
        Self::ProtocolState,
        Self::DynamicGlobalProperty,
        Self::BlockSummary,
        Self::Transaction,
        Self::GeneratedTransaction,
        Self::TableId,
        Self::Code,
        Self::KeyValue,
        Self::Index64,
        Self::Index128,
        Self::Index256,
        Self::IndexDouble,
        Self::IndexLongDouble,
        Self::Permission,
        Self::PermissionLink,
        Self::ResourceLimits,
        Self::ResourceUsage,
        Self::ResourceLimitsState,
        Self::ResourceLimitsConfig,
    ];

    /// Returns the exact NUL-terminated section name written by Spring v8.
    #[must_use]
    pub const fn section_name(self) -> &'static str {
        match self {
            Self::ChainSnapshotHeader => "eosio::chain::chain_snapshot_header",
            Self::BlockState => "eosio::chain::block_state",
            Self::Account => "eosio::chain::account_object",
            Self::AccountMetadata => "eosio::chain::account_metadata_object",
            Self::AccountRamCorrection => "eosio::chain::account_ram_correction_object",
            Self::GlobalProperty => "eosio::chain::global_property_object",
            Self::ProtocolState => "eosio::chain::protocol_state_object",
            Self::DynamicGlobalProperty => "eosio::chain::dynamic_global_property_object",
            Self::BlockSummary => "eosio::chain::block_summary_object",
            Self::Transaction => "eosio::chain::transaction_object",
            Self::GeneratedTransaction => "eosio::chain::generated_transaction_object",
            Self::TableId => "eosio::chain::table_id_object",
            Self::Code => "eosio::chain::code_object",
            Self::KeyValue => "eosio::chain::key_value_object",
            Self::Index64 => "eosio::chain::index64_object",
            Self::Index128 => "eosio::chain::index128_object",
            Self::Index256 => "eosio::chain::index256_object",
            Self::IndexDouble => "eosio::chain::index_double_object",
            Self::IndexLongDouble => "eosio::chain::index_long_double_object",
            Self::Permission => "eosio::chain::permission_object",
            Self::PermissionLink => "eosio::chain::permission_link_object",
            Self::ResourceLimits => "eosio::chain::resource_limits::resource_limits_object",
            Self::ResourceUsage => "eosio::chain::resource_limits::resource_usage_object",
            Self::ResourceLimitsState => {
                "eosio::chain::resource_limits::resource_limits_state_object"
            }
            Self::ResourceLimitsConfig => {
                "eosio::chain::resource_limits::resource_limits_config_object"
            }
        }
    }

    /// Resolves a Spring section name string into a [`SnapshotSection`].
    #[must_use]
    pub fn from_section_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|s| s.section_name() == name)
    }
}
