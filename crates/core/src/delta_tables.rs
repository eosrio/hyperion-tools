//! Complete 19-table Spring SHiP `table_delta` decoder (`v0` & `v1`) with
//! exact `contract_index256` per-half 16-byte byte-order normalization.
//!
//! Verified field-for-field against `AntelopeIO/spring` (`e6a99f68b`):
//! - `libraries/state_history/create_deltas.cpp:147-185`
//! - `libraries/state_history/include/eosio/state_history/serialization.hpp:186-555`
//! - `libraries/state_history/abi.cpp:693-742`

use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::block_extensions::{
    Cursor, KeyWeight, ProducerAuthority, decode_producer_authority, decode_public_key_cursor,
    encode_producer_authority, encode_public_key, put_bytes, put_varuint,
};

/// All **19** table names emitted by Spring's `pack_deltas()` (`create_deltas.cpp:147-185`).
pub const SHIP_DELTA_TABLES: [&str; 19] = [
    "account",
    "account_metadata",
    "code",
    "contract_table",
    "contract_row",
    "contract_index64",
    "contract_index128",
    "contract_index256",
    "contract_index_double",
    "contract_index_long_double",
    "global_property",
    "generated_transaction",
    "protocol_state",
    "permission",
    "permission_link",
    "resource_limits",
    "resource_usage",
    "resource_limits_state",
    "resource_limits_config",
];

/// Normalizes a SHiP `contract_index256` 32-byte key back to Spring chainbase /
/// snapshot little-endian `[u128; 2]` order.
///
/// Spring's `serialization.hpp:263-271` reverses each 16-byte half independently
/// when emitting `contract_index256` deltas. Reversing both halves back yields
/// the exact chainbase `key256_t` (`std::array<uint128_t, 2>`).
#[must_use]
pub fn normalize_index256_from_ship(mut raw: [u8; 32]) -> [u128; 2] {
    raw[..16].reverse();
    raw[16..].reverse();
    let lo = u128::from_le_bytes(raw[..16].try_into().unwrap());
    let hi = u128::from_le_bytes(raw[16..].try_into().unwrap());
    [lo, hi]
}

/// Encodes a chainbase little-endian `[u128; 2]` `key256_t` into SHiP wire byte
/// order (each 16-byte half reversed, inverse of [`normalize_index256_from_ship`]).
#[must_use]
pub fn encode_index256_for_ship(key: [u128; 2]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[..16].copy_from_slice(&key[0].to_le_bytes());
    out[16..].copy_from_slice(&key[1].to_le_bytes());
    out[..16].reverse();
    out[16..].reverse();
    out
}

/// Raw borrowed row inside a SHiP `table_delta`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawDeltaRow<'a> {
    /// `true` = insert/update (row present in state); `false` = delete (row removed).
    pub present: bool,
    /// Raw FC-encoded row bytes (starting with the row's struct version varuint).
    pub data: &'a [u8],
}

/// Raw borrowed table delta group inside a block's `deltas` payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawTableDelta<'a> {
    /// `table_delta` variant / struct version (`0` = `table_delta_v0`, `1` = `table_delta_v1`).
    pub struct_version: u32,
    /// Table name (one of [`SHIP_DELTA_TABLES`]).
    pub name: &'a str,
    /// Borrowed row entries.
    pub rows: Vec<RawDeltaRow<'a>>,
}

/// Walks every `table_delta` in a decompressed SHiP `deltas` buffer (supporting
/// both `table_delta_v0` and `table_delta_v1` framing) and invokes `f` on each table.
pub fn for_each_table_delta<'a>(
    deltas: &'a [u8],
    mut f: impl FnMut(RawTableDelta<'a>) -> Result<()>,
) -> Result<()> {
    let mut cur = Cursor::new(deltas);
    let n_tables = cur.varuint32("table_delta[].len")? as usize;
    for _ in 0..n_tables {
        let struct_version = cur.varuint32("table_delta.variant")?;
        ensure!(
            struct_version <= 1,
            "unsupported table_delta variant {struct_version} (expected 0 or 1)"
        );
        let name_len = cur.varuint32("table_delta.name.len")? as usize;
        let name_bytes = cur.take(name_len, "table_delta.name")?;
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| anyhow::anyhow!("table_delta.name: invalid UTF-8"))?;
        let n_rows = cur.varuint32("table_delta.rows.len")? as usize;
        let mut rows = Vec::with_capacity(n_rows.min(cur.remaining()));
        for _ in 0..n_rows {
            // Spring `row_pair`: present byte (bool/u8) + bytes data.
            let present = match cur.u8("row_pair.present")? {
                0 => false,
                1 => true,
                other => bail!("invalid row_pair.present byte {other}"),
            };
            let data_len = cur.varuint32("row_pair.data.len")? as usize;
            let data = cur.take(data_len, "row_pair.data")?;
            rows.push(RawDeltaRow { present, data });
        }
        f(RawTableDelta {
            struct_version,
            name,
            rows,
        })?;
    }
    ensure!(
        cur.remaining() == 0,
        "table_delta[] had {} trailing bytes",
        cur.remaining()
    );
    Ok(())
}

/// `account_v0` (`serialization.hpp:186-193`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountDelta {
    pub name: u64,
    pub creation_date: u32,
    pub abi: Vec<u8>,
}

/// `account_metadata_v0` (`serialization.hpp:196-209`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountMetadataDelta {
    pub name: u64,
    pub privileged: bool,
    pub last_code_update: i64,
    pub code: Option<AccountCodeRef>,
}

/// Optional code descriptor in `account_metadata_v0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountCodeRef {
    pub vm_type: u8,
    pub vm_version: u8,
    pub code_hash: [u8; 32],
}

/// `code_v0` (`serialization.hpp:212-219`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeDelta {
    pub vm_type: u8,
    pub vm_version: u8,
    pub code_hash: [u8; 32],
    pub code: Vec<u8>,
}

/// `contract_table_v0` (`serialization.hpp:222-229`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractTableDelta {
    pub code: u64,
    pub scope: u64,
    pub table: u64,
    pub payer: u64,
}

/// `contract_row_v0` (`serialization.hpp:232-241`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractRowDelta {
    pub code: u64,
    pub scope: u64,
    pub table: u64,
    pub primary_key: u64,
    pub payer: u64,
    pub value: Vec<u8>,
}

/// `contract_index64_v0` (`serialization.hpp:273-288`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractIndex64Delta {
    pub code: u64,
    pub scope: u64,
    pub table: u64,
    pub primary_key: u64,
    pub payer: u64,
    pub secondary_key: u64,
}

/// `contract_index128_v0` (`serialization.hpp:273-293`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractIndex128Delta {
    pub code: u64,
    pub scope: u64,
    pub table: u64,
    pub primary_key: u64,
    pub payer: u64,
    pub secondary_key: u128,
}

/// `contract_index256_v0` (`serialization.hpp:263-298`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractIndex256Delta {
    pub code: u64,
    pub scope: u64,
    pub table: u64,
    pub primary_key: u64,
    pub payer: u64,
    /// Exact chainbase little-endian `[u128; 2]` key after reversing each 16-byte SHiP half.
    pub secondary_key: [u128; 2],
    /// Raw 32-byte SHiP wire key as emitted by `serialization.hpp:263-271`.
    pub raw_ship_key: [u8; 32],
}

/// `contract_index_double_v0` (`serialization.hpp:249-303`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractIndexDoubleDelta {
    pub code: u64,
    pub scope: u64,
    pub table: u64,
    pub primary_key: u64,
    pub payer: u64,
    /// Exact raw IEEE-754 bits (preserves `-0.0` vs `+0.0`).
    pub secondary_key_bits: u64,
}

/// `contract_index_long_double_v0` (`serialization.hpp:256-308`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractIndexLongDoubleDelta {
    pub code: u64,
    pub scope: u64,
    pub table: u64,
    pub primary_key: u64,
    pub payer: u64,
    /// Exact raw 16-byte IEEE-754 quad-precision bits.
    pub secondary_key_bits: [u8; 16],
}

/// `chain_config_v0` / `chain_config_v1` (`serialization.hpp:333-354`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ChainConfigDelta {
    pub max_block_net_usage: u64,
    pub target_block_net_usage_pct: u32,
    pub max_transaction_net_usage: u32,
    pub base_per_transaction_net_usage: u32,
    pub net_usage_leeway: u32,
    pub context_free_discount_net_usage_num: u32,
    pub context_free_discount_net_usage_den: u32,
    pub max_block_cpu_usage: u32,
    pub target_block_cpu_usage_pct: u32,
    pub max_transaction_cpu_usage: u32,
    pub min_transaction_cpu_usage: u32,
    pub max_transaction_lifetime: u32,
    pub deferred_trx_expiration_window: u32,
    pub max_transaction_delay: u32,
    pub max_inline_action_size: u32,
    pub max_inline_action_depth: u16,
    pub max_authority_depth: u16,
    /// Present in `chain_config_v1`, `None` in legacy `chain_config_v0`.
    pub max_action_return_value_size: Option<u32>,
}

/// `wasm_config_v0` (`serialization.hpp:357-371`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WasmConfigDelta {
    pub max_mutable_global_bytes: u32,
    pub max_table_elements: u32,
    pub max_section_elements: u32,
    pub max_linear_memory_init: u32,
    pub max_func_local_bytes: u32,
    pub max_nested_structures: u32,
    pub max_symbol_bytes: u32,
    pub max_module_bytes: u32,
    pub max_code_bytes: u32,
    pub max_pages: u32,
    pub max_call_depth: u32,
}

/// `producer_authority_schedule` inside `global_property_v0`/`v1`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProducerAuthorityScheduleDelta {
    pub version: u32,
    pub producers: Vec<ProducerAuthority>,
}

/// `global_property_v0` / `global_property_v1` (`serialization.hpp:374-382`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GlobalPropertyDelta {
    pub proposed_schedule_block_num: Option<u32>,
    pub proposed_schedule: ProducerAuthorityScheduleDelta,
    pub configuration: ChainConfigDelta,
    /// Present in `global_property_v1`, `None` in legacy `global_property_v0`.
    pub chain_id: Option<[u8; 32]>,
    /// Present in `global_property_v1`, `None` in legacy `global_property_v0`.
    pub wasm_configuration: Option<WasmConfigDelta>,
}

/// `generated_transaction_v0` (`serialization.hpp:385-393`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedTransactionDelta {
    pub sender: u64,
    pub sender_id: u128,
    pub payer: u64,
    pub trx_id: [u8; 32],
    pub packed_trx: Vec<u8>,
}

/// `activated_protocol_feature_v0` (`serialization.hpp:396-401`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivatedProtocolFeatureDelta {
    pub feature_digest: [u8; 32],
    pub activation_block_num: u32,
}

/// `protocol_state_v0` (`serialization.hpp:404-408`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProtocolStateDelta {
    pub activated_protocol_features: Vec<ActivatedProtocolFeatureDelta>,
}

/// `permission_level_weight` inside `permission_v0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionLevelWeightDelta {
    pub actor: u64,
    pub permission: u64,
    pub weight: u16,
}

/// `wait_weight` inside `permission_v0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitWeightDelta {
    pub wait_sec: u32,
    pub weight: u16,
}

/// `authority` inside `permission_v0` (`serialization.hpp:439-445`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AuthorityDelta {
    pub threshold: u32,
    pub keys: Vec<KeyWeight>,
    pub accounts: Vec<PermissionLevelWeightDelta>,
    pub waits: Vec<WaitWeightDelta>,
}

/// `permission_v0` (`serialization.hpp:448-470`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionDelta {
    pub owner: u64,
    pub name: u64,
    pub parent: u64,
    pub last_updated: i64,
    pub auth: AuthorityDelta,
}

/// `permission_link_v0` (`serialization.hpp:473-480`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionLinkDelta {
    pub account: u64,
    pub code: u64,
    pub message_type: u64,
    pub required_permission: u64,
}

/// `resource_limits_v0` (`serialization.hpp:483-492`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceLimitsDelta {
    pub owner: u64,
    pub net_weight: i64,
    pub cpu_weight: i64,
    pub ram_bytes: i64,
}

/// `usage_accumulator_v0` (`serialization.hpp:495-501`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UsageAccumulatorDelta {
    pub last_ordinal: u32,
    pub value_ex: u64,
    pub consumed: u64,
}

/// `resource_usage_v0` (`serialization.hpp:504-511`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceUsageDelta {
    pub owner: u64,
    pub net_usage: UsageAccumulatorDelta,
    pub cpu_usage: UsageAccumulatorDelta,
    pub ram_usage: u64,
}

/// `resource_limits_state_v0` (`serialization.hpp:514-524`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ResourceLimitsStateDelta {
    pub average_block_net_usage: UsageAccumulatorDelta,
    pub average_block_cpu_usage: UsageAccumulatorDelta,
    pub total_net_weight: u64,
    pub total_cpu_weight: u64,
    pub total_ram_bytes: u64,
    pub virtual_net_limit: u64,
    pub virtual_cpu_limit: u64,
}

/// `resource_limits_ratio_v0` (`serialization.hpp:527-532`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ResourceLimitsRatioDelta {
    pub numerator: u64,
    pub denominator: u64,
}

/// `elastic_limit_parameters_v0` (`serialization.hpp:535-544`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ElasticLimitParametersDelta {
    pub target: u64,
    pub max: u64,
    pub periods: u32,
    pub max_multiplier: u32,
    pub contract_rate: ResourceLimitsRatioDelta,
    pub expand_rate: ResourceLimitsRatioDelta,
}

/// `resource_limits_config_v0` (`serialization.hpp:548-555`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ResourceLimitsConfigDelta {
    pub cpu_limit_parameters: ElasticLimitParametersDelta,
    pub net_limit_parameters: ElasticLimitParametersDelta,
    pub account_cpu_usage_average_window: u32,
    pub account_net_usage_average_window: u32,
}

/// Typed decoded row across all **19** Spring SHiP delta tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeltaRow {
    Account(AccountDelta),
    AccountMetadata(AccountMetadataDelta),
    Code(CodeDelta),
    ContractTable(ContractTableDelta),
    ContractRow(ContractRowDelta),
    ContractIndex64(ContractIndex64Delta),
    ContractIndex128(ContractIndex128Delta),
    ContractIndex256(ContractIndex256Delta),
    ContractIndexDouble(ContractIndexDoubleDelta),
    ContractIndexLongDouble(ContractIndexLongDoubleDelta),
    GlobalProperty(GlobalPropertyDelta),
    GeneratedTransaction(GeneratedTransactionDelta),
    ProtocolState(ProtocolStateDelta),
    Permission(PermissionDelta),
    PermissionLink(PermissionLinkDelta),
    ResourceLimits(ResourceLimitsDelta),
    ResourceUsage(ResourceUsageDelta),
    ResourceLimitsState(ResourceLimitsStateDelta),
    ResourceLimitsConfig(ResourceLimitsConfigDelta),
    /// Unknown table preserved as raw bytes for forward compatibility.
    Unknown {
        table: String,
        raw: Vec<u8>,
    },
}

/// One decoded row paired with its SHiP `present` flag (`true` = upsert, `false` = delete).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedDeltaEntry {
    pub present: bool,
    pub row: DeltaRow,
}

/// One decoded SHiP table delta containing all its typed row entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedTableDelta {
    pub struct_version: u32,
    pub name: String,
    pub rows: Vec<DecodedDeltaEntry>,
}

/// Decodes an entire decompressed SHiP `deltas` buffer across all 19 tables.
pub fn decode_all_table_deltas(deltas: &[u8]) -> Result<Vec<DecodedTableDelta>> {
    let mut out = Vec::new();
    for_each_table_delta(deltas, |tbl| {
        let mut rows = Vec::with_capacity(tbl.rows.len());
        for raw_row in tbl.rows {
            rows.push(DecodedDeltaEntry {
                present: raw_row.present,
                row: decode_delta_row(tbl.name, raw_row.data)?,
            });
        }
        out.push(DecodedTableDelta {
            struct_version: tbl.struct_version,
            name: tbl.name.to_owned(),
            rows,
        });
        Ok(())
    })?;
    Ok(out)
}

/// Decodes a single SHiP `table_delta` row payload for `table_name`.
pub fn decode_delta_row(table_name: &str, data: &[u8]) -> Result<DeltaRow> {
    let mut cur = Cursor::new(data);
    let row = match table_name {
        "account" => {
            expect_variant(&mut cur, "account", 0)?;
            DeltaRow::Account(AccountDelta {
                name: cur.u64("account.name")?,
                creation_date: cur.u32("account.creation_date")?,
                abi: cur.bytes("account.abi")?,
            })
        }
        "account_metadata" => {
            expect_variant(&mut cur, "account_metadata", 0)?;
            let name = cur.u64("account_metadata.name")?;
            let privileged = cur.bool("account_metadata.privileged")?;
            let last_code_update = cur.i64("account_metadata.last_code_update")?;
            let code = if cur.bool("account_metadata.has_code")? {
                Some(AccountCodeRef {
                    vm_type: cur.u8("account_metadata.vm_type")?,
                    vm_version: cur.u8("account_metadata.vm_version")?,
                    code_hash: cur.array::<32>("account_metadata.code_hash")?,
                })
            } else {
                None
            };
            DeltaRow::AccountMetadata(AccountMetadataDelta {
                name,
                privileged,
                last_code_update,
                code,
            })
        }
        "code" => {
            expect_variant(&mut cur, "code", 0)?;
            DeltaRow::Code(CodeDelta {
                vm_type: cur.u8("code.vm_type")?,
                vm_version: cur.u8("code.vm_version")?,
                code_hash: cur.array::<32>("code.code_hash")?,
                code: cur.bytes("code.code")?,
            })
        }
        "contract_table" => {
            expect_variant(&mut cur, "contract_table", 0)?;
            DeltaRow::ContractTable(ContractTableDelta {
                code: cur.u64("contract_table.code")?,
                scope: cur.u64("contract_table.scope")?,
                table: cur.u64("contract_table.table")?,
                payer: cur.u64("contract_table.payer")?,
            })
        }
        "contract_row" => {
            expect_variant(&mut cur, "contract_row", 0)?;
            DeltaRow::ContractRow(ContractRowDelta {
                code: cur.u64("contract_row.code")?,
                scope: cur.u64("contract_row.scope")?,
                table: cur.u64("contract_row.table")?,
                primary_key: cur.u64("contract_row.primary_key")?,
                payer: cur.u64("contract_row.payer")?,
                value: cur.bytes("contract_row.value")?,
            })
        }
        "contract_index64" => {
            expect_variant(&mut cur, "contract_index64", 0)?;
            DeltaRow::ContractIndex64(ContractIndex64Delta {
                code: cur.u64("idx64.code")?,
                scope: cur.u64("idx64.scope")?,
                table: cur.u64("idx64.table")?,
                primary_key: cur.u64("idx64.primary_key")?,
                payer: cur.u64("idx64.payer")?,
                secondary_key: cur.u64("idx64.secondary_key")?,
            })
        }
        "contract_index128" => {
            expect_variant(&mut cur, "contract_index128", 0)?;
            DeltaRow::ContractIndex128(ContractIndex128Delta {
                code: cur.u64("idx128.code")?,
                scope: cur.u64("idx128.scope")?,
                table: cur.u64("idx128.table")?,
                primary_key: cur.u64("idx128.primary_key")?,
                payer: cur.u64("idx128.payer")?,
                secondary_key: cur.u128("idx128.secondary_key")?,
            })
        }
        "contract_index256" => {
            expect_variant(&mut cur, "contract_index256", 0)?;
            let code = cur.u64("idx256.code")?;
            let scope = cur.u64("idx256.scope")?;
            let table = cur.u64("idx256.table")?;
            let primary_key = cur.u64("idx256.primary_key")?;
            let payer = cur.u64("idx256.payer")?;
            let raw_ship_key = cur.array::<32>("idx256.secondary_key")?;
            let secondary_key = normalize_index256_from_ship(raw_ship_key);
            DeltaRow::ContractIndex256(ContractIndex256Delta {
                code,
                scope,
                table,
                primary_key,
                payer,
                secondary_key,
                raw_ship_key,
            })
        }
        "contract_index_double" => {
            expect_variant(&mut cur, "contract_index_double", 0)?;
            DeltaRow::ContractIndexDouble(ContractIndexDoubleDelta {
                code: cur.u64("idx_double.code")?,
                scope: cur.u64("idx_double.scope")?,
                table: cur.u64("idx_double.table")?,
                primary_key: cur.u64("idx_double.primary_key")?,
                payer: cur.u64("idx_double.payer")?,
                secondary_key_bits: cur.u64("idx_double.secondary_key")?,
            })
        }
        "contract_index_long_double" => {
            expect_variant(&mut cur, "contract_index_long_double", 0)?;
            DeltaRow::ContractIndexLongDouble(ContractIndexLongDoubleDelta {
                code: cur.u64("idx_long_double.code")?,
                scope: cur.u64("idx_long_double.scope")?,
                table: cur.u64("idx_long_double.table")?,
                primary_key: cur.u64("idx_long_double.primary_key")?,
                payer: cur.u64("idx_long_double.payer")?,
                secondary_key_bits: cur.array::<16>("idx_long_double.secondary_key")?,
            })
        }
        "global_property" => {
            let ver = cur.varuint32("global_property.variant")?;
            ensure!(ver <= 1, "unknown global_property variant {ver}");
            let proposed_schedule_block_num = if cur.bool("proposed_schedule_block_num?")? {
                Some(cur.u32("proposed_schedule_block_num")?)
            } else {
                None
            };
            let proposed_schedule = ProducerAuthorityScheduleDelta {
                version: cur.u32("proposed_schedule.version")?,
                producers: cur.vec(decode_producer_authority)?,
            };
            let configuration = decode_chain_config(&mut cur)?;
            let (chain_id, wasm_configuration) = if ver >= 1 {
                let cid = cur.array::<32>("global_property.chain_id")?;
                let wasm = decode_wasm_config(&mut cur)?;
                (Some(cid), Some(wasm))
            } else {
                (None, None)
            };
            DeltaRow::GlobalProperty(GlobalPropertyDelta {
                proposed_schedule_block_num,
                proposed_schedule,
                configuration,
                chain_id,
                wasm_configuration,
            })
        }
        "generated_transaction" => {
            expect_variant(&mut cur, "generated_transaction", 0)?;
            DeltaRow::GeneratedTransaction(GeneratedTransactionDelta {
                sender: cur.u64("generated_transaction.sender")?,
                sender_id: cur.u128("generated_transaction.sender_id")?,
                payer: cur.u64("generated_transaction.payer")?,
                trx_id: cur.array::<32>("generated_transaction.trx_id")?,
                packed_trx: cur.bytes("generated_transaction.packed_trx")?,
            })
        }
        "protocol_state" => {
            expect_variant(&mut cur, "protocol_state", 0)?;
            let features = cur.vec(|c| {
                expect_variant(c, "activated_protocol_feature", 0)?;
                Ok(ActivatedProtocolFeatureDelta {
                    feature_digest: c.array::<32>("activated_protocol_feature.digest")?,
                    activation_block_num: c.u32("activated_protocol_feature.block_num")?,
                })
            })?;
            DeltaRow::ProtocolState(ProtocolStateDelta {
                activated_protocol_features: features,
            })
        }
        "permission" => {
            expect_variant(&mut cur, "permission", 0)?;
            let owner = cur.u64("permission.owner")?;
            let name = cur.u64("permission.name")?;
            let parent = cur.u64("permission.parent")?;
            let last_updated = cur.i64("permission.last_updated")?;
            let threshold = cur.u32("authority.threshold")?;
            let keys = cur.vec(|c| {
                Ok(KeyWeight {
                    key: decode_public_key_cursor(c)?,
                    weight: c.u16("key_weight.weight")?,
                })
            })?;
            let accounts = cur.vec(|c| {
                Ok(PermissionLevelWeightDelta {
                    actor: c.u64("permission_level.actor")?,
                    permission: c.u64("permission_level.permission")?,
                    weight: c.u16("permission_level_weight.weight")?,
                })
            })?;
            let waits = cur.vec(|c| {
                Ok(WaitWeightDelta {
                    wait_sec: c.u32("wait_weight.wait_sec")?,
                    weight: c.u16("wait_weight.weight")?,
                })
            })?;
            DeltaRow::Permission(PermissionDelta {
                owner,
                name,
                parent,
                last_updated,
                auth: AuthorityDelta {
                    threshold,
                    keys,
                    accounts,
                    waits,
                },
            })
        }
        "permission_link" => {
            expect_variant(&mut cur, "permission_link", 0)?;
            DeltaRow::PermissionLink(PermissionLinkDelta {
                account: cur.u64("permission_link.account")?,
                code: cur.u64("permission_link.code")?,
                message_type: cur.u64("permission_link.message_type")?,
                required_permission: cur.u64("permission_link.required_permission")?,
            })
        }
        "resource_limits" => {
            expect_variant(&mut cur, "resource_limits", 0)?;
            DeltaRow::ResourceLimits(ResourceLimitsDelta {
                owner: cur.u64("resource_limits.owner")?,
                net_weight: cur.i64("resource_limits.net_weight")?,
                cpu_weight: cur.i64("resource_limits.cpu_weight")?,
                ram_bytes: cur.i64("resource_limits.ram_bytes")?,
            })
        }
        "resource_usage" => {
            expect_variant(&mut cur, "resource_usage", 0)?;
            DeltaRow::ResourceUsage(ResourceUsageDelta {
                owner: cur.u64("resource_usage.owner")?,
                net_usage: decode_usage_accumulator(&mut cur)?,
                cpu_usage: decode_usage_accumulator(&mut cur)?,
                ram_usage: cur.u64("resource_usage.ram_usage")?,
            })
        }
        "resource_limits_state" => {
            expect_variant(&mut cur, "resource_limits_state", 0)?;
            DeltaRow::ResourceLimitsState(ResourceLimitsStateDelta {
                average_block_net_usage: decode_usage_accumulator(&mut cur)?,
                average_block_cpu_usage: decode_usage_accumulator(&mut cur)?,
                total_net_weight: cur.u64("resource_limits_state.total_net_weight")?,
                total_cpu_weight: cur.u64("resource_limits_state.total_cpu_weight")?,
                total_ram_bytes: cur.u64("resource_limits_state.total_ram_bytes")?,
                virtual_net_limit: cur.u64("resource_limits_state.virtual_net_limit")?,
                virtual_cpu_limit: cur.u64("resource_limits_state.virtual_cpu_limit")?,
            })
        }
        "resource_limits_config" => {
            expect_variant(&mut cur, "resource_limits_config", 0)?;
            DeltaRow::ResourceLimitsConfig(ResourceLimitsConfigDelta {
                cpu_limit_parameters: decode_elastic_limit_params(&mut cur)?,
                net_limit_parameters: decode_elastic_limit_params(&mut cur)?,
                account_cpu_usage_average_window: cur.u32("account_cpu_usage_average_window")?,
                account_net_usage_average_window: cur.u32("account_net_usage_average_window")?,
            })
        }
        _ => {
            return Ok(DeltaRow::Unknown {
                table: table_name.to_owned(),
                raw: data.to_vec(),
            });
        }
    };

    ensure!(
        cur.remaining() == 0,
        "SHiP delta row for '{table_name}' had {} trailing bytes",
        cur.remaining()
    );
    Ok(row)
}

/// Encodes a [`DeltaRow`] back into canonical Spring SHiP `table_delta` row bytes.
#[must_use]
pub fn encode_delta_row(row: &DeltaRow) -> Vec<u8> {
    let mut out = Vec::new();
    match row {
        DeltaRow::Account(a) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&a.name.to_le_bytes());
            out.extend_from_slice(&a.creation_date.to_le_bytes());
            put_bytes(&mut out, &a.abi);
        }
        DeltaRow::AccountMetadata(m) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&m.name.to_le_bytes());
            out.push(u8::from(m.privileged));
            out.extend_from_slice(&m.last_code_update.to_le_bytes());
            match m.code {
                Some(c) => {
                    out.push(1);
                    out.push(c.vm_type);
                    out.push(c.vm_version);
                    out.extend_from_slice(&c.code_hash);
                }
                None => out.push(0),
            }
        }
        DeltaRow::Code(c) => {
            put_varuint(&mut out, 0);
            out.push(c.vm_type);
            out.push(c.vm_version);
            out.extend_from_slice(&c.code_hash);
            put_bytes(&mut out, &c.code);
        }
        DeltaRow::ContractTable(t) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&t.code.to_le_bytes());
            out.extend_from_slice(&t.scope.to_le_bytes());
            out.extend_from_slice(&t.table.to_le_bytes());
            out.extend_from_slice(&t.payer.to_le_bytes());
        }
        DeltaRow::ContractRow(r) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&r.code.to_le_bytes());
            out.extend_from_slice(&r.scope.to_le_bytes());
            out.extend_from_slice(&r.table.to_le_bytes());
            out.extend_from_slice(&r.primary_key.to_le_bytes());
            out.extend_from_slice(&r.payer.to_le_bytes());
            put_bytes(&mut out, &r.value);
        }
        DeltaRow::ContractIndex64(i) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&i.code.to_le_bytes());
            out.extend_from_slice(&i.scope.to_le_bytes());
            out.extend_from_slice(&i.table.to_le_bytes());
            out.extend_from_slice(&i.primary_key.to_le_bytes());
            out.extend_from_slice(&i.payer.to_le_bytes());
            out.extend_from_slice(&i.secondary_key.to_le_bytes());
        }
        DeltaRow::ContractIndex128(i) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&i.code.to_le_bytes());
            out.extend_from_slice(&i.scope.to_le_bytes());
            out.extend_from_slice(&i.table.to_le_bytes());
            out.extend_from_slice(&i.primary_key.to_le_bytes());
            out.extend_from_slice(&i.payer.to_le_bytes());
            out.extend_from_slice(&i.secondary_key.to_le_bytes());
        }
        DeltaRow::ContractIndex256(i) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&i.code.to_le_bytes());
            out.extend_from_slice(&i.scope.to_le_bytes());
            out.extend_from_slice(&i.table.to_le_bytes());
            out.extend_from_slice(&i.primary_key.to_le_bytes());
            out.extend_from_slice(&i.payer.to_le_bytes());
            out.extend_from_slice(&encode_index256_for_ship(i.secondary_key));
        }
        DeltaRow::ContractIndexDouble(i) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&i.code.to_le_bytes());
            out.extend_from_slice(&i.scope.to_le_bytes());
            out.extend_from_slice(&i.table.to_le_bytes());
            out.extend_from_slice(&i.primary_key.to_le_bytes());
            out.extend_from_slice(&i.payer.to_le_bytes());
            out.extend_from_slice(&i.secondary_key_bits.to_le_bytes());
        }
        DeltaRow::ContractIndexLongDouble(i) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&i.code.to_le_bytes());
            out.extend_from_slice(&i.scope.to_le_bytes());
            out.extend_from_slice(&i.table.to_le_bytes());
            out.extend_from_slice(&i.primary_key.to_le_bytes());
            out.extend_from_slice(&i.payer.to_le_bytes());
            out.extend_from_slice(&i.secondary_key_bits);
        }
        DeltaRow::GlobalProperty(g) => {
            let is_v1 = g.chain_id.is_some() && g.wasm_configuration.is_some();
            put_varuint(&mut out, u64::from(is_v1));
            match g.proposed_schedule_block_num {
                Some(n) => {
                    out.push(1);
                    out.extend_from_slice(&n.to_le_bytes());
                }
                None => out.push(0),
            }
            out.extend_from_slice(&g.proposed_schedule.version.to_le_bytes());
            put_varuint(&mut out, g.proposed_schedule.producers.len() as u64);
            for p in &g.proposed_schedule.producers {
                encode_producer_authority(&mut out, p);
            }
            encode_chain_config(&mut out, &g.configuration);
            if is_v1 {
                out.extend_from_slice(&g.chain_id.unwrap());
                encode_wasm_config(&mut out, &g.wasm_configuration.unwrap());
            }
        }
        DeltaRow::GeneratedTransaction(g) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&g.sender.to_le_bytes());
            out.extend_from_slice(&g.sender_id.to_le_bytes());
            out.extend_from_slice(&g.payer.to_le_bytes());
            out.extend_from_slice(&g.trx_id);
            put_bytes(&mut out, &g.packed_trx);
        }
        DeltaRow::ProtocolState(p) => {
            put_varuint(&mut out, 0);
            put_varuint(&mut out, p.activated_protocol_features.len() as u64);
            for f in &p.activated_protocol_features {
                put_varuint(&mut out, 0);
                out.extend_from_slice(&f.feature_digest);
                out.extend_from_slice(&f.activation_block_num.to_le_bytes());
            }
        }
        DeltaRow::Permission(p) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&p.owner.to_le_bytes());
            out.extend_from_slice(&p.name.to_le_bytes());
            out.extend_from_slice(&p.parent.to_le_bytes());
            out.extend_from_slice(&p.last_updated.to_le_bytes());
            out.extend_from_slice(&p.auth.threshold.to_le_bytes());
            put_varuint(&mut out, p.auth.keys.len() as u64);
            for k in &p.auth.keys {
                encode_public_key(&mut out, &k.key);
                out.extend_from_slice(&k.weight.to_le_bytes());
            }
            put_varuint(&mut out, p.auth.accounts.len() as u64);
            for a in &p.auth.accounts {
                out.extend_from_slice(&a.actor.to_le_bytes());
                out.extend_from_slice(&a.permission.to_le_bytes());
                out.extend_from_slice(&a.weight.to_le_bytes());
            }
            put_varuint(&mut out, p.auth.waits.len() as u64);
            for w in &p.auth.waits {
                out.extend_from_slice(&w.wait_sec.to_le_bytes());
                out.extend_from_slice(&w.weight.to_le_bytes());
            }
        }
        DeltaRow::PermissionLink(pl) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&pl.account.to_le_bytes());
            out.extend_from_slice(&pl.code.to_le_bytes());
            out.extend_from_slice(&pl.message_type.to_le_bytes());
            out.extend_from_slice(&pl.required_permission.to_le_bytes());
        }
        DeltaRow::ResourceLimits(rl) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&rl.owner.to_le_bytes());
            out.extend_from_slice(&rl.net_weight.to_le_bytes());
            out.extend_from_slice(&rl.cpu_weight.to_le_bytes());
            out.extend_from_slice(&rl.ram_bytes.to_le_bytes());
        }
        DeltaRow::ResourceUsage(ru) => {
            put_varuint(&mut out, 0);
            out.extend_from_slice(&ru.owner.to_le_bytes());
            encode_usage_accumulator(&mut out, &ru.net_usage);
            encode_usage_accumulator(&mut out, &ru.cpu_usage);
            out.extend_from_slice(&ru.ram_usage.to_le_bytes());
        }
        DeltaRow::ResourceLimitsState(s) => {
            put_varuint(&mut out, 0);
            encode_usage_accumulator(&mut out, &s.average_block_net_usage);
            encode_usage_accumulator(&mut out, &s.average_block_cpu_usage);
            out.extend_from_slice(&s.total_net_weight.to_le_bytes());
            out.extend_from_slice(&s.total_cpu_weight.to_le_bytes());
            out.extend_from_slice(&s.total_ram_bytes.to_le_bytes());
            out.extend_from_slice(&s.virtual_net_limit.to_le_bytes());
            out.extend_from_slice(&s.virtual_cpu_limit.to_le_bytes());
        }
        DeltaRow::ResourceLimitsConfig(c) => {
            put_varuint(&mut out, 0);
            encode_elastic_limit_params(&mut out, &c.cpu_limit_parameters);
            encode_elastic_limit_params(&mut out, &c.net_limit_parameters);
            out.extend_from_slice(&c.account_cpu_usage_average_window.to_le_bytes());
            out.extend_from_slice(&c.account_net_usage_average_window.to_le_bytes());
        }
        DeltaRow::Unknown { raw, .. } => out.extend_from_slice(raw),
    }
    out
}

/// Encodes a slice of [`DecodedTableDelta`] values into a complete SHiP `table_delta[]` byte payload.
#[must_use]
pub fn encode_all_table_deltas(tables: &[DecodedTableDelta]) -> Vec<u8> {
    let mut out = Vec::new();
    put_varuint(&mut out, tables.len() as u64);
    for t in tables {
        put_varuint(&mut out, u64::from(t.struct_version));
        put_bytes(&mut out, t.name.as_bytes());
        put_varuint(&mut out, t.rows.len() as u64);
        for entry in &t.rows {
            out.push(u8::from(entry.present));
            let encoded = encode_delta_row(&entry.row);
            put_bytes(&mut out, &encoded);
        }
    }
    out
}

fn expect_variant(cur: &mut Cursor<'_>, name: &'static str, expected: u32) -> Result<()> {
    let actual = cur.varuint32(name)?;
    ensure!(
        actual == expected,
        "{name}: expected struct variant {expected}, got {actual}"
    );
    Ok(())
}

fn decode_chain_config(cur: &mut Cursor<'_>) -> Result<ChainConfigDelta> {
    let ver = cur.varuint32("chain_config.variant")?;
    ensure!(ver <= 1, "unknown chain_config variant {ver}");
    let max_block_net_usage = cur.u64("chain_config.max_block_net_usage")?;
    let target_block_net_usage_pct = cur.u32("chain_config.target_block_net_usage_pct")?;
    let max_transaction_net_usage = cur.u32("chain_config.max_transaction_net_usage")?;
    let base_per_transaction_net_usage = cur.u32("chain_config.base_per_transaction_net_usage")?;
    let net_usage_leeway = cur.u32("chain_config.net_usage_leeway")?;
    let context_free_discount_net_usage_num =
        cur.u32("chain_config.context_free_discount_net_usage_num")?;
    let context_free_discount_net_usage_den =
        cur.u32("chain_config.context_free_discount_net_usage_den")?;
    let max_block_cpu_usage = cur.u32("chain_config.max_block_cpu_usage")?;
    let target_block_cpu_usage_pct = cur.u32("chain_config.target_block_cpu_usage_pct")?;
    let max_transaction_cpu_usage = cur.u32("chain_config.max_transaction_cpu_usage")?;
    let min_transaction_cpu_usage = cur.u32("chain_config.min_transaction_cpu_usage")?;
    let max_transaction_lifetime = cur.u32("chain_config.max_transaction_lifetime")?;
    let deferred_trx_expiration_window = cur.u32("chain_config.deferred_trx_expiration_window")?;
    let max_transaction_delay = cur.u32("chain_config.max_transaction_delay")?;
    let max_inline_action_size = cur.u32("chain_config.max_inline_action_size")?;
    let max_inline_action_depth = cur.u16("chain_config.max_inline_action_depth")?;
    let max_authority_depth = cur.u16("chain_config.max_authority_depth")?;
    let max_action_return_value_size = if ver >= 1 {
        Some(cur.u32("chain_config.max_action_return_value_size")?)
    } else {
        None
    };
    Ok(ChainConfigDelta {
        max_block_net_usage,
        target_block_net_usage_pct,
        max_transaction_net_usage,
        base_per_transaction_net_usage,
        net_usage_leeway,
        context_free_discount_net_usage_num,
        context_free_discount_net_usage_den,
        max_block_cpu_usage,
        target_block_cpu_usage_pct,
        max_transaction_cpu_usage,
        min_transaction_cpu_usage,
        max_transaction_lifetime,
        deferred_trx_expiration_window,
        max_transaction_delay,
        max_inline_action_size,
        max_inline_action_depth,
        max_authority_depth,
        max_action_return_value_size,
    })
}

fn encode_chain_config(out: &mut Vec<u8>, c: &ChainConfigDelta) {
    put_varuint(out, u64::from(c.max_action_return_value_size.is_some()));
    out.extend_from_slice(&c.max_block_net_usage.to_le_bytes());
    out.extend_from_slice(&c.target_block_net_usage_pct.to_le_bytes());
    out.extend_from_slice(&c.max_transaction_net_usage.to_le_bytes());
    out.extend_from_slice(&c.base_per_transaction_net_usage.to_le_bytes());
    out.extend_from_slice(&c.net_usage_leeway.to_le_bytes());
    out.extend_from_slice(&c.context_free_discount_net_usage_num.to_le_bytes());
    out.extend_from_slice(&c.context_free_discount_net_usage_den.to_le_bytes());
    out.extend_from_slice(&c.max_block_cpu_usage.to_le_bytes());
    out.extend_from_slice(&c.target_block_cpu_usage_pct.to_le_bytes());
    out.extend_from_slice(&c.max_transaction_cpu_usage.to_le_bytes());
    out.extend_from_slice(&c.min_transaction_cpu_usage.to_le_bytes());
    out.extend_from_slice(&c.max_transaction_lifetime.to_le_bytes());
    out.extend_from_slice(&c.deferred_trx_expiration_window.to_le_bytes());
    out.extend_from_slice(&c.max_transaction_delay.to_le_bytes());
    out.extend_from_slice(&c.max_inline_action_size.to_le_bytes());
    out.extend_from_slice(&c.max_inline_action_depth.to_le_bytes());
    out.extend_from_slice(&c.max_authority_depth.to_le_bytes());
    if let Some(max_ret) = c.max_action_return_value_size {
        out.extend_from_slice(&max_ret.to_le_bytes());
    }
}

fn decode_wasm_config(cur: &mut Cursor<'_>) -> Result<WasmConfigDelta> {
    expect_variant(cur, "wasm_config", 0)?;
    Ok(WasmConfigDelta {
        max_mutable_global_bytes: cur.u32("wasm_config.max_mutable_global_bytes")?,
        max_table_elements: cur.u32("wasm_config.max_table_elements")?,
        max_section_elements: cur.u32("wasm_config.max_section_elements")?,
        max_linear_memory_init: cur.u32("wasm_config.max_linear_memory_init")?,
        max_func_local_bytes: cur.u32("wasm_config.max_func_local_bytes")?,
        max_nested_structures: cur.u32("wasm_config.max_nested_structures")?,
        max_symbol_bytes: cur.u32("wasm_config.max_symbol_bytes")?,
        max_module_bytes: cur.u32("wasm_config.max_module_bytes")?,
        max_code_bytes: cur.u32("wasm_config.max_code_bytes")?,
        max_pages: cur.u32("wasm_config.max_pages")?,
        max_call_depth: cur.u32("wasm_config.max_call_depth")?,
    })
}

fn encode_wasm_config(out: &mut Vec<u8>, w: &WasmConfigDelta) {
    put_varuint(out, 0);
    out.extend_from_slice(&w.max_mutable_global_bytes.to_le_bytes());
    out.extend_from_slice(&w.max_table_elements.to_le_bytes());
    out.extend_from_slice(&w.max_section_elements.to_le_bytes());
    out.extend_from_slice(&w.max_linear_memory_init.to_le_bytes());
    out.extend_from_slice(&w.max_func_local_bytes.to_le_bytes());
    out.extend_from_slice(&w.max_nested_structures.to_le_bytes());
    out.extend_from_slice(&w.max_symbol_bytes.to_le_bytes());
    out.extend_from_slice(&w.max_module_bytes.to_le_bytes());
    out.extend_from_slice(&w.max_code_bytes.to_le_bytes());
    out.extend_from_slice(&w.max_pages.to_le_bytes());
    out.extend_from_slice(&w.max_call_depth.to_le_bytes());
}

fn decode_usage_accumulator(cur: &mut Cursor<'_>) -> Result<UsageAccumulatorDelta> {
    expect_variant(cur, "usage_accumulator", 0)?;
    Ok(UsageAccumulatorDelta {
        last_ordinal: cur.u32("usage_accumulator.last_ordinal")?,
        value_ex: cur.u64("usage_accumulator.value_ex")?,
        consumed: cur.u64("usage_accumulator.consumed")?,
    })
}

fn encode_usage_accumulator(out: &mut Vec<u8>, u: &UsageAccumulatorDelta) {
    put_varuint(out, 0);
    out.extend_from_slice(&u.last_ordinal.to_le_bytes());
    out.extend_from_slice(&u.value_ex.to_le_bytes());
    out.extend_from_slice(&u.consumed.to_le_bytes());
}

fn decode_ratio(cur: &mut Cursor<'_>) -> Result<ResourceLimitsRatioDelta> {
    expect_variant(cur, "resource_limits_ratio", 0)?;
    Ok(ResourceLimitsRatioDelta {
        numerator: cur.u64("ratio.numerator")?,
        denominator: cur.u64("ratio.denominator")?,
    })
}

fn encode_ratio(out: &mut Vec<u8>, r: &ResourceLimitsRatioDelta) {
    put_varuint(out, 0);
    out.extend_from_slice(&r.numerator.to_le_bytes());
    out.extend_from_slice(&r.denominator.to_le_bytes());
}

fn decode_elastic_limit_params(cur: &mut Cursor<'_>) -> Result<ElasticLimitParametersDelta> {
    expect_variant(cur, "elastic_limit_parameters", 0)?;
    Ok(ElasticLimitParametersDelta {
        target: cur.u64("elastic.target")?,
        max: cur.u64("elastic.max")?,
        periods: cur.u32("elastic.periods")?,
        max_multiplier: cur.u32("elastic.max_multiplier")?,
        contract_rate: decode_ratio(cur)?,
        expand_rate: decode_ratio(cur)?,
    })
}

fn encode_elastic_limit_params(out: &mut Vec<u8>, p: &ElasticLimitParametersDelta) {
    put_varuint(out, 0);
    out.extend_from_slice(&p.target.to_le_bytes());
    out.extend_from_slice(&p.max.to_le_bytes());
    out.extend_from_slice(&p.periods.to_le_bytes());
    out.extend_from_slice(&p.max_multiplier.to_le_bytes());
    encode_ratio(out, &p.contract_rate);
    encode_ratio(out, &p.expand_rate);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block_extensions::{BlockSigningAuthority, OwnedPublicKey};

    #[test]
    fn index256_half_word_reversal_matches_spring_serialization() {
        let key: [u128; 2] = [
            0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10,
            0x1112_1314_1516_1718_191a_1b1c_1d1e_1f20,
        ];
        let ship_bytes = encode_index256_for_ship(key);
        // Each 16-byte LE word is byte-reversed (producing big-endian per 16-byte half).
        assert_eq!(&ship_bytes[..4], &[0x01, 0x02, 0x03, 0x04]);
        assert_eq!(&ship_bytes[16..20], &[0x11, 0x12, 0x13, 0x14]);
        assert_eq!(normalize_index256_from_ship(ship_bytes), key);
    }

    #[test]
    fn decodes_and_round_trips_all_19_ship_delta_tables_v0_and_v1() {
        assert_eq!(SHIP_DELTA_TABLES.len(), 19);

        let key256 = [0xaa00_bb11_cc22_dd33_ee44_ff55_6677_8899u128, 0x1234_5678];
        let sample_rows: Vec<(&str, DeltaRow)> = vec![
            (
                "account",
                DeltaRow::Account(AccountDelta {
                    name: 1,
                    creation_date: 10,
                    abi: vec![1, 2, 3],
                }),
            ),
            (
                "account_metadata",
                DeltaRow::AccountMetadata(AccountMetadataDelta {
                    name: 1,
                    privileged: true,
                    last_code_update: 123_456,
                    code: Some(AccountCodeRef {
                        vm_type: 0,
                        vm_version: 0,
                        code_hash: [0xaa; 32],
                    }),
                }),
            ),
            (
                "code",
                DeltaRow::Code(CodeDelta {
                    vm_type: 0,
                    vm_version: 0,
                    code_hash: [0xaa; 32],
                    code: b"\0asm\x01\x00\x00\x00".to_vec(),
                }),
            ),
            (
                "contract_table",
                DeltaRow::ContractTable(ContractTableDelta {
                    code: 1,
                    scope: 2,
                    table: 3,
                    payer: 4,
                }),
            ),
            (
                "contract_row",
                DeltaRow::ContractRow(ContractRowDelta {
                    code: 1,
                    scope: 2,
                    table: 3,
                    primary_key: 99,
                    payer: 4,
                    value: vec![9, 8, 7],
                }),
            ),
            (
                "contract_index64",
                DeltaRow::ContractIndex64(ContractIndex64Delta {
                    code: 1,
                    scope: 2,
                    table: 3,
                    primary_key: 99,
                    payer: 4,
                    secondary_key: 777,
                }),
            ),
            (
                "contract_index128",
                DeltaRow::ContractIndex128(ContractIndex128Delta {
                    code: 1,
                    scope: 2,
                    table: 3,
                    primary_key: 99,
                    payer: 4,
                    secondary_key: 888,
                }),
            ),
            (
                "contract_index256",
                DeltaRow::ContractIndex256(ContractIndex256Delta {
                    code: 1,
                    scope: 2,
                    table: 3,
                    primary_key: 99,
                    payer: 4,
                    secondary_key: key256,
                    raw_ship_key: encode_index256_for_ship(key256),
                }),
            ),
            (
                "contract_index_double",
                DeltaRow::ContractIndexDouble(ContractIndexDoubleDelta {
                    code: 1,
                    scope: 2,
                    table: 3,
                    primary_key: 99,
                    payer: 4,
                    secondary_key_bits: 0x8000_0000_0000_0000, // -0.0
                }),
            ),
            (
                "contract_index_long_double",
                DeltaRow::ContractIndexLongDouble(ContractIndexLongDoubleDelta {
                    code: 1,
                    scope: 2,
                    table: 3,
                    primary_key: 99,
                    payer: 4,
                    secondary_key_bits: [0x40; 16],
                }),
            ),
            (
                "global_property",
                DeltaRow::GlobalProperty(GlobalPropertyDelta {
                    proposed_schedule_block_num: Some(42),
                    proposed_schedule: ProducerAuthorityScheduleDelta {
                        version: 2,
                        producers: vec![ProducerAuthority {
                            producer_name: 1,
                            authority: BlockSigningAuthority::V0 {
                                threshold: 1,
                                keys: vec![KeyWeight {
                                    key: OwnedPublicKey::K1([0x02; 33]),
                                    weight: 1,
                                }],
                            },
                        }],
                    },
                    configuration: ChainConfigDelta {
                        max_block_net_usage: 1_048_576,
                        max_action_return_value_size: Some(256),
                        ..ChainConfigDelta::default()
                    },
                    chain_id: Some([0xac; 32]),
                    wasm_configuration: Some(WasmConfigDelta {
                        max_pages: 528,
                        max_call_depth: 251,
                        ..WasmConfigDelta::default()
                    }),
                }),
            ),
            (
                "generated_transaction",
                DeltaRow::GeneratedTransaction(GeneratedTransactionDelta {
                    sender: 1,
                    sender_id: 2,
                    payer: 3,
                    trx_id: [0x55; 32],
                    packed_trx: vec![4, 5],
                }),
            ),
            (
                "protocol_state",
                DeltaRow::ProtocolState(ProtocolStateDelta {
                    activated_protocol_features: vec![ActivatedProtocolFeatureDelta {
                        feature_digest: [0xfe; 32],
                        activation_block_num: 123,
                    }],
                }),
            ),
            (
                "permission",
                DeltaRow::Permission(PermissionDelta {
                    owner: 1,
                    name: 2,
                    parent: 3,
                    last_updated: 999,
                    auth: AuthorityDelta {
                        threshold: 1,
                        keys: vec![KeyWeight {
                            key: OwnedPublicKey::R1([0x03; 33]),
                            weight: 1,
                        }],
                        accounts: vec![PermissionLevelWeightDelta {
                            actor: 1,
                            permission: 2,
                            weight: 1,
                        }],
                        waits: vec![WaitWeightDelta {
                            wait_sec: 5,
                            weight: 1,
                        }],
                    },
                }),
            ),
            (
                "permission_link",
                DeltaRow::PermissionLink(PermissionLinkDelta {
                    account: 1,
                    code: 2,
                    message_type: 3,
                    required_permission: 4,
                }),
            ),
            (
                "resource_limits",
                DeltaRow::ResourceLimits(ResourceLimitsDelta {
                    owner: 1,
                    net_weight: 100,
                    cpu_weight: 200,
                    ram_bytes: -1,
                }),
            ),
            (
                "resource_usage",
                DeltaRow::ResourceUsage(ResourceUsageDelta {
                    owner: 1,
                    net_usage: UsageAccumulatorDelta {
                        last_ordinal: 1,
                        value_ex: 2,
                        consumed: 3,
                    },
                    cpu_usage: UsageAccumulatorDelta::default(),
                    ram_usage: 4096,
                }),
            ),
            (
                "resource_limits_state",
                DeltaRow::ResourceLimitsState(ResourceLimitsStateDelta {
                    total_net_weight: 10,
                    total_cpu_weight: 20,
                    total_ram_bytes: 30,
                    virtual_net_limit: 40,
                    virtual_cpu_limit: 50,
                    ..ResourceLimitsStateDelta::default()
                }),
            ),
            (
                "resource_limits_config",
                DeltaRow::ResourceLimitsConfig(ResourceLimitsConfigDelta {
                    cpu_limit_parameters: ElasticLimitParametersDelta {
                        target: 20_000,
                        max: 200_000,
                        periods: 120,
                        max_multiplier: 1000,
                        contract_rate: ResourceLimitsRatioDelta {
                            numerator: 99,
                            denominator: 100,
                        },
                        expand_rate: ResourceLimitsRatioDelta {
                            numerator: 1000,
                            denominator: 999,
                        },
                    },
                    net_limit_parameters: ElasticLimitParametersDelta::default(),
                    account_cpu_usage_average_window: 172_800,
                    account_net_usage_average_window: 172_800,
                }),
            ),
        ];

        assert_eq!(sample_rows.len(), 19);
        for (i, (name, _)) in sample_rows.iter().enumerate() {
            assert_eq!(*name, SHIP_DELTA_TABLES[i]);
        }

        for struct_version in [0u32, 1u32] {
            let tables: Vec<DecodedTableDelta> = sample_rows
                .iter()
                .enumerate()
                .map(|(idx, (name, row))| DecodedTableDelta {
                    struct_version,
                    name: (*name).to_owned(),
                    rows: vec![DecodedDeltaEntry {
                        present: idx % 2 == 0,
                        row: row.clone(),
                    }],
                })
                .collect();

            let encoded = encode_all_table_deltas(&tables);
            let decoded = decode_all_table_deltas(&encoded).unwrap();
            assert_eq!(decoded, tables);
        }
    }
}
