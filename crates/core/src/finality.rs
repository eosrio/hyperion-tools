//! Typed Savanna `finality_data_t` codec (`finality_data_history.log`) and
//! SHiP `get_blocks_result_v0` / `get_blocks_result_v1` (and forward-compatible
//! `get_blocks_result_v2`) envelope decoding.
//!
//! Field layouts verified verbatim against `AntelopeIO/spring` (`e6a99f68b`):
//! - `libraries/chain/include/eosio/chain/block_state.hpp:53-69,207`
//! - `libraries/chain/include/eosio/chain/block_header_state.hpp:25-49`
//! - `libraries/chain/block_header_state.cpp:39-71`
//! - `libraries/state_history/include/eosio/state_history/types.hpp:122-143`
//! - `libraries/state_history/abi.cpp:602-629,685`
//! - `plugins/state_history_plugin/state_history_plugin.cpp:205-215`

use anyhow::{Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};

/// Consensus `MAX_SIZE_OF_BYTE_ARRAYS` (20 MiB, `config.hpp:93`).
const MAX_BYTE_ARRAY: usize = 20 * 1024 * 1024;

/// `finalizer_authority_with_string_key` (`finalizer_authority.hpp:20-34`, `abi.cpp:602-607`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinalizerAuthorityWithStringKey {
    pub description: String,
    pub weight: u64,
    /// Base64url-encoded BLS public key string (`PUB_BLS_...`).
    pub public_key: String,
}

/// `finalizer_policy_with_string_key` (`finalizer_policy.hpp:58-76,86`, `abi.cpp:609-614`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinalizerPolicyWithStringKey {
    pub generation: u32,
    pub threshold: u64,
    pub finalizers: Vec<FinalizerAuthorityWithStringKey>,
}

/// Decoded Spring 1.x `eosio::chain::finality_data_t` stored in
/// `finality_data_history.log` (`state_history_plugin.cpp:211-213`) and served in
/// SHiP `get_blocks_result_v1::finality_data` (`abi.cpp:616-628`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FinalityData {
    pub major_version: u32,
    pub minor_version: u32,
    pub active_finalizer_policy_generation: u32,
    pub action_mroot: [u8; 32],
    pub reversible_blocks_mroot: [u8; 32],
    pub latest_qc_claim_block_num: u32,
    pub latest_qc_claim_finality_digest: [u8; 32],
    pub latest_qc_claim_timestamp: u32,
    pub base_digest: [u8; 32],
    /// Present only on Savanna genesis or blocks promoting a finalizer policy to pending.
    pub pending_finalizer_policy: Option<FinalizerPolicyWithStringKey>,
    pub last_pending_finalizer_policy_generation: u32,
}

impl FinalityData {
    /// Computes Spring's Savanna `finality_digest` (`block_header_state.cpp:39-71`)
    /// from this `FinalityData` combined with the block's `timestamp`, `finality_tree_digest`
    /// (`header.action_mroot` / `finality_mroot()`), `last_pending_fin_pol_digest`, and
    /// `last_pending_fin_pol_start_timestamp`.
    #[cfg(feature = "archive")]
    #[must_use]
    pub fn compute_finality_digest(
        &self,
        block_timestamp: u32,
        finality_tree_digest: [u8; 32],
        last_pending_fin_pol_digest: [u8; 32],
        last_pending_fin_pol_start_timestamp: u32,
    ) -> [u8; 32] {
        use sha2::{Digest, Sha256};

        // level_3_commitments_t (block_header_state.hpp:25-32)
        let mut l3 = Sha256::new();
        l3.update(self.reversible_blocks_mroot);
        l3.update(self.latest_qc_claim_block_num.to_le_bytes());
        l3.update(self.latest_qc_claim_finality_digest);
        l3.update(self.latest_qc_claim_timestamp.to_le_bytes());
        l3.update(block_timestamp.to_le_bytes());
        l3.update(self.base_digest);
        let l3_digest: [u8; 32] = l3.finalize().into();

        // level_2_commitments_t (block_header_state.hpp:35-39)
        let mut l2 = Sha256::new();
        l2.update(last_pending_fin_pol_digest);
        l2.update(last_pending_fin_pol_start_timestamp.to_le_bytes());
        l2.update(l3_digest);
        let l2_digest: [u8; 32] = l2.finalize().into();

        // finality_digest_data_v1 (block_header_state.hpp:42-49)
        let mut fin = Sha256::new();
        fin.update(self.major_version.to_le_bytes());
        fin.update(self.minor_version.to_le_bytes());
        fin.update(self.active_finalizer_policy_generation.to_le_bytes());
        fin.update(self.last_pending_finalizer_policy_generation.to_le_bytes());
        fin.update(finality_tree_digest);
        fin.update(l2_digest);
        fin.finalize().into()
    }
}

/// Decodes a Spring `finality_data_t` byte buffer (from `finality_data_history.log`
/// or `get_blocks_result_v1::finality_data`).
pub fn decode_finality_data(buf: &[u8]) -> Result<FinalityData> {
    let mut cur = SliceCursor::new(buf);
    let major_version = cur.u32("finality_data.major_version")?;
    let minor_version = cur.u32("finality_data.minor_version")?;
    let active_finalizer_policy_generation =
        cur.u32("finality_data.active_finalizer_policy_generation")?;
    let action_mroot = cur.id("finality_data.action_mroot")?;
    let reversible_blocks_mroot = cur.id("finality_data.reversible_blocks_mroot")?;
    let latest_qc_claim_block_num = cur.u32("finality_data.latest_qc_claim_block_num")?;
    let latest_qc_claim_finality_digest =
        cur.id("finality_data.latest_qc_claim_finality_digest")?;
    let latest_qc_claim_timestamp = cur.u32("finality_data.latest_qc_claim_timestamp")?;
    let base_digest = cur.id("finality_data.base_digest")?;

    let pending_finalizer_policy = if cur.bool("finality_data.pending_finalizer_policy")? {
        let generation = cur.u32("pending_finalizer_policy.generation")?;
        let threshold = cur.u64("pending_finalizer_policy.threshold")?;
        let count = cur.varuint32("pending_finalizer_policy.finalizers.len")? as usize;
        let mut finalizers = Vec::with_capacity(count.min(cur.remaining()));
        for _ in 0..count {
            let description = cur.string("finalizer_authority.description")?;
            let weight = cur.u64("finalizer_authority.weight")?;
            let public_key = cur.string("finalizer_authority.public_key")?;
            finalizers.push(FinalizerAuthorityWithStringKey {
                description,
                weight,
                public_key,
            });
        }
        Some(FinalizerPolicyWithStringKey {
            generation,
            threshold,
            finalizers,
        })
    } else {
        None
    };

    let last_pending_finalizer_policy_generation =
        cur.u32("finality_data.last_pending_finalizer_policy_generation")?;

    ensure!(
        cur.remaining() == 0,
        "finality_data had {} trailing bytes",
        cur.remaining()
    );

    Ok(FinalityData {
        major_version,
        minor_version,
        active_finalizer_policy_generation,
        action_mroot,
        reversible_blocks_mroot,
        latest_qc_claim_block_num,
        latest_qc_claim_finality_digest,
        latest_qc_claim_timestamp,
        base_digest,
        pending_finalizer_policy,
        last_pending_finalizer_policy_generation,
    })
}

/// Encodes a [`FinalityData`] in canonical Spring `fc::raw::pack` format
/// (`state_history_plugin.cpp:213`).
#[must_use]
pub fn encode_finality_data(data: &FinalityData) -> Vec<u8> {
    let mut out = Vec::with_capacity(200);
    out.extend_from_slice(&data.major_version.to_le_bytes());
    out.extend_from_slice(&data.minor_version.to_le_bytes());
    out.extend_from_slice(&data.active_finalizer_policy_generation.to_le_bytes());
    out.extend_from_slice(&data.action_mroot);
    out.extend_from_slice(&data.reversible_blocks_mroot);
    out.extend_from_slice(&data.latest_qc_claim_block_num.to_le_bytes());
    out.extend_from_slice(&data.latest_qc_claim_finality_digest);
    out.extend_from_slice(&data.latest_qc_claim_timestamp.to_le_bytes());
    out.extend_from_slice(&data.base_digest);
    match &data.pending_finalizer_policy {
        Some(pol) => {
            out.push(1);
            out.extend_from_slice(&pol.generation.to_le_bytes());
            out.extend_from_slice(&pol.threshold.to_le_bytes());
            put_varuint(&mut out, pol.finalizers.len() as u64);
            for f in &pol.finalizers {
                put_string(&mut out, &f.description);
                out.extend_from_slice(&f.weight.to_le_bytes());
                put_string(&mut out, &f.public_key);
            }
        }
        None => out.push(0),
    }
    out.extend_from_slice(&data.last_pending_finalizer_policy_generation.to_le_bytes());
    out
}

/// Variant of a SHiP `get_blocks_result_*` message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlocksResultVersion {
    /// `get_blocks_result_v0` (SHiP `result` variant index `1`, no `finality_data`).
    V0,
    /// `get_blocks_result_v1` (SHiP `result` variant index `2`, Spring 1.x Savanna `finality_data`).
    V1,
    /// Forward-compatible `get_blocks_result_v2` (variant index `4`, reserved for extended forks).
    V2,
}

/// Decoded `block_position` (`block_num` + 32-byte `block_id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BlockPosition {
    pub block_num: u32,
    pub block_id: [u8; 32],
}

/// Zero-copy parsed SHiP `get_blocks_result_v0` / `v1` / `v2` envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlocksResultEnvelope<'a> {
    pub version: BlocksResultVersion,
    pub head: BlockPosition,
    pub last_irreversible: BlockPosition,
    pub this_block: Option<BlockPosition>,
    pub prev_block: Option<BlockPosition>,
    pub block: Option<&'a [u8]>,
    pub traces: Option<&'a [u8]>,
    pub deltas: Option<&'a [u8]>,
    /// Raw `finality_data` bytes (`Some` only in `v1` / `v2` when requested and present).
    pub finality_data: Option<&'a [u8]>,
}

impl<'a> BlocksResultEnvelope<'a> {
    /// Decodes `self.finality_data` into a typed [`FinalityData`] if present and non-empty.
    pub fn decode_finality_data(&self) -> Result<Option<FinalityData>> {
        match self.finality_data {
            Some(bytes) if !bytes.is_empty() => Ok(Some(decode_finality_data(bytes)?)),
            _ => Ok(None),
        }
    }
}

/// Parses a SHiP `get_blocks_result_v0` (variant 1), `get_blocks_result_v1` (variant 2,
/// Spring 1.x Savanna finality), or forward-compatible `get_blocks_result_v2` (variant 4)
/// message zero-copy.
pub fn parse_blocks_result(bin: &[u8]) -> Result<BlocksResultEnvelope<'_>> {
    let mut cur = SliceCursor::new(bin);
    let variant = cur.varuint32("result variant")?;
    let version = match variant {
        1 => BlocksResultVersion::V0,
        2 => BlocksResultVersion::V1,
        4 => BlocksResultVersion::V2,
        other => bail!("expected get_blocks_result variant (1=v0, 2=v1, 4=v2), got {other}"),
    };

    let head = cur.block_pos("head")?;
    let last_irreversible = cur.block_pos("last_irreversible")?;
    let this_block = if cur.bool("this_block?")? {
        Some(cur.block_pos("this_block")?)
    } else {
        None
    };
    let prev_block = if cur.bool("prev_block?")? {
        Some(cur.block_pos("prev_block")?)
    } else {
        None
    };

    let block = cur.opt_bytes("block")?;
    let traces = cur.opt_bytes("traces")?;
    let deltas = cur.opt_bytes("deltas")?;
    let finality_data = match version {
        BlocksResultVersion::V0 => None,
        BlocksResultVersion::V1 | BlocksResultVersion::V2 => cur.opt_bytes("finality_data")?,
    };

    Ok(BlocksResultEnvelope {
        version,
        head,
        last_irreversible,
        this_block,
        prev_block,
        block,
        traces,
        deltas,
        finality_data,
    })
}

/// Internal zero-dependency borrowed FC slice cursor.
struct SliceCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> SliceCursor<'a> {
    const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    const fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn take(&mut self, n: usize, ctx: &'static str) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| anyhow!("{ctx}: length overflow"))?;
        let slice = self.buf.get(self.pos..end).ok_or_else(|| {
            anyhow!(
                "{ctx}: unexpected EOF (need {n}, have {})",
                self.remaining()
            )
        })?;
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self, ctx: &'static str) -> Result<u8> {
        Ok(self.take(1, ctx)?[0])
    }

    fn bool(&mut self, ctx: &'static str) -> Result<bool> {
        match self.u8(ctx)? {
            0 => Ok(false),
            1 => Ok(true),
            other => bail!("{ctx}: invalid bool byte {other}"),
        }
    }

    fn u32(&mut self, ctx: &'static str) -> Result<u32> {
        let s = self.take(4, ctx)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn u64(&mut self, ctx: &'static str) -> Result<u64> {
        let s = self.take(8, ctx)?;
        Ok(u64::from_le_bytes(s.try_into().unwrap()))
    }

    fn id(&mut self, ctx: &'static str) -> Result<[u8; 32]> {
        let s = self.take(32, ctx)?;
        Ok(s.try_into().unwrap())
    }

    fn block_pos(&mut self, ctx: &'static str) -> Result<BlockPosition> {
        Ok(BlockPosition {
            block_num: self.u32(ctx)?,
            block_id: self.id(ctx)?,
        })
    }

    fn varuint32(&mut self, ctx: &'static str) -> Result<u32> {
        let mut value = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = self.u8(ctx)?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return u32::try_from(value).map_err(|_| anyhow!("{ctx}: varuint32 overflow"));
            }
            shift += 7;
            ensure!(shift < 35, "{ctx}: varuint32 exceeded 5 bytes");
        }
    }

    fn varuint64(&mut self, ctx: &'static str) -> Result<u64> {
        let mut value = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = self.u8(ctx)?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
            shift += 7;
            ensure!(shift <= 63, "{ctx}: varuint64 overflow");
        }
    }

    fn opt_bytes(&mut self, ctx: &'static str) -> Result<Option<&'a [u8]>> {
        if !self.bool(ctx)? {
            return Ok(None);
        }
        let len = usize::try_from(self.varuint64(ctx)?)
            .map_err(|_| anyhow!("{ctx}: length overflows usize"))?;
        Ok(Some(self.take(len, ctx)?))
    }

    fn string(&mut self, ctx: &'static str) -> Result<String> {
        let len = self.varuint32(ctx)? as usize;
        ensure!(
            len <= MAX_BYTE_ARRAY,
            "{ctx}: string len {len} exceeds MAX_SIZE_OF_BYTE_ARRAYS"
        );
        let bytes = self.take(len, ctx)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| anyhow!("{ctx}: invalid UTF-8"))
    }
}

fn put_varuint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut byte = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if v == 0 {
            break;
        }
    }
}

fn put_string(out: &mut Vec<u8>, s: &str) {
    put_varuint(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_finality_data() -> FinalityData {
        FinalityData {
            major_version: 1,
            minor_version: 0,
            active_finalizer_policy_generation: 4,
            action_mroot: [0x11; 32],
            reversible_blocks_mroot: [0x22; 32],
            latest_qc_claim_block_num: 123_450,
            latest_qc_claim_finality_digest: [0x33; 32],
            latest_qc_claim_timestamp: 999_100,
            base_digest: [0x44; 32],
            pending_finalizer_policy: Some(FinalizerPolicyWithStringKey {
                generation: 5,
                threshold: 15,
                finalizers: vec![FinalizerAuthorityWithStringKey {
                    description: "bp1".to_owned(),
                    weight: 15,
                    public_key: "PUB_BLS_sample".to_owned(),
                }],
            }),
            last_pending_finalizer_policy_generation: 5,
        }
    }

    #[test]
    fn finality_data_round_trips_with_and_without_pending_policy() {
        let with_pol = sample_finality_data();
        let bytes = encode_finality_data(&with_pol);
        assert_eq!(decode_finality_data(&bytes).unwrap(), with_pol);

        let mut without_pol = with_pol;
        without_pol.pending_finalizer_policy = None;
        let bytes2 = encode_finality_data(&without_pol);
        assert_eq!(decode_finality_data(&bytes2).unwrap(), without_pol);
    }

    #[test]
    fn parses_get_blocks_result_v0_v1_and_v2() {
        let fin = sample_finality_data();
        let fin_bytes = encode_finality_data(&fin);

        for (variant, expected_ver, has_fin) in [
            (1u8, BlocksResultVersion::V0, false),
            (2u8, BlocksResultVersion::V1, true),
            (4u8, BlocksResultVersion::V2, true),
        ] {
            let mut msg = vec![variant];
            // head + lib (36B each)
            msg.extend_from_slice(&500u32.to_le_bytes());
            msg.extend_from_slice(&[0xaa; 32]);
            msg.extend_from_slice(&498u32.to_le_bytes());
            msg.extend_from_slice(&[0xbb; 32]);
            // this_block = Some(499)
            msg.push(1);
            msg.extend_from_slice(&499u32.to_le_bytes());
            msg.extend_from_slice(&[0xcc; 32]);
            // prev_block = None
            msg.push(0);
            // block = Some([1, 2])
            msg.push(1);
            msg.push(2);
            msg.extend_from_slice(&[1, 2]);
            // traces = None
            msg.push(0);
            // deltas = Some([0x00])
            msg.push(1);
            msg.push(1);
            msg.push(0x00);
            if has_fin {
                msg.push(1);
                put_varuint(&mut msg, fin_bytes.len() as u64);
                msg.extend_from_slice(&fin_bytes);
            }

            let env = parse_blocks_result(&msg).unwrap();
            assert_eq!(env.version, expected_ver);
            assert_eq!(env.this_block.unwrap().block_num, 499);
            assert_eq!(env.block, Some(&[1u8, 2][..]));
            assert_eq!(env.deltas, Some(&[0x00u8][..]));
            if has_fin {
                assert_eq!(env.decode_finality_data().unwrap(), Some(fin.clone()));
            } else {
                assert_eq!(env.finality_data, None);
            }
        }
    }
}
