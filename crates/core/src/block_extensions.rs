//! Typed decoders and encoders for Antelope Spring block header extensions and
//! signed block extensions (including Savanna `finality_extension` and
//! `quorum_certificate_extension`).
//!
//! Extension IDs and layouts verified verbatim against `AntelopeIO/spring` (`e6a99f68b`):
//! - Header extensions (`block_header.hpp:20-24`):
//!   - `0`: `protocol_feature_activation` (`protocol_feature_activation.hpp:8,33`)
//!   - `1`: `producer_schedule_change_extension` (`producer_schedule.hpp:277-287`)
//!   - `2`: `finality_extension` (`finality_extension.hpp:10-35`)
//! - Signed block extensions (`block.hpp:55-86,144-145`):
//!   - `2`: `additional_block_signatures_extension`
//!   - `3`: `quorum_certificate_extension` (`qc.hpp:65-91`, `bitutil.hpp:36`, `bls_signature.hpp:120-135`)

use anyhow::{Result, anyhow, bail, ensure};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// Header extension ID: `protocol_feature_activation`.
pub const HEADER_EXT_PROTOCOL_FEATURE_ACTIVATION: u16 = 0;
/// Header extension ID: `producer_schedule_change_extension`.
pub const HEADER_EXT_PRODUCER_SCHEDULE_CHANGE: u16 = 1;
/// Header extension ID: Savanna `finality_extension`.
pub const HEADER_EXT_FINALITY: u16 = 2;

/// Signed block extension ID: `additional_block_signatures_extension`.
pub const BLOCK_EXT_ADDITIONAL_SIGNATURES: u16 = 2;
/// Signed block extension ID: Savanna `quorum_certificate_extension`.
pub const BLOCK_EXT_QUORUM_CERTIFICATE: u16 = 3;

const MAX_BYTE_ARRAY: usize = 20 * 1024 * 1024;

mod serde_fixed_33 {
    use super::*;

    pub fn serialize<S: Serializer>(v: &[u8; 33], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(v)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 33], D::Error> {
        Vec::<u8>::deserialize(d)?
            .try_into()
            .map_err(|_| de::Error::custom("expected 33 bytes"))
    }
}

mod serde_fixed_65 {
    use super::*;

    pub fn serialize<S: Serializer>(v: &[u8; 65], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(v)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 65], D::Error> {
        Vec::<u8>::deserialize(d)?
            .try_into()
            .map_err(|_| de::Error::custom("expected 65 bytes"))
    }
}

mod serde_fixed_96 {
    use super::*;

    pub fn serialize<S: Serializer>(v: &[u8; 96], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(v)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 96], D::Error> {
        Vec::<u8>::deserialize(d)?
            .try_into()
            .map_err(|_| de::Error::custom("expected 96 bytes"))
    }
}

mod serde_fixed_192 {
    use super::*;

    pub fn serialize<S: Serializer>(v: &[u8; 192], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(v)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 192], D::Error> {
        Vec::<u8>::deserialize(d)?
            .try_into()
            .map_err(|_| de::Error::custom("expected 192 bytes"))
    }
}

/// Owned `fc::crypto::public_key` (`K1 = 0`, `R1 = 1`, `WebAuthn = 2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnedPublicKey {
    K1(#[serde(with = "serde_fixed_33")] [u8; 33]),
    R1(#[serde(with = "serde_fixed_33")] [u8; 33]),
    WebAuthn {
        #[serde(with = "serde_fixed_33")]
        point: [u8; 33],
        user_presence: u8,
        rpid: String,
    },
}

/// Owned `fc::crypto::signature` (`K1 = 0`, `R1 = 1`, `WebAuthn = 2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnedSignature {
    K1(#[serde(with = "serde_fixed_65")] [u8; 65]),
    R1(#[serde(with = "serde_fixed_65")] [u8; 65]),
    WebAuthn {
        #[serde(with = "serde_fixed_65")]
        compact: [u8; 65],
        auth_data: Vec<u8>,
        client_json: Vec<u8>,
    },
}

/// `key_weight` (`authority.hpp:95-100`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyWeight {
    pub key: OwnedPublicKey,
    pub weight: u16,
}

/// `block_signing_authority` (`std::variant<block_signing_authority_v0>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockSigningAuthority {
    V0 {
        threshold: u32,
        keys: Vec<KeyWeight>,
    },
}

/// `producer_authority` (`producer_schedule.hpp`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProducerAuthority {
    pub producer_name: u64,
    pub authority: BlockSigningAuthority,
}

/// Header extension `0`: `protocol_feature_activation` (`protocol_feature_activation.hpp:7-13,33`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProtocolFeatureActivation {
    pub protocol_features: Vec<[u8; 32]>,
}

/// Header extension `1`: `producer_schedule_change_extension` (`producer_schedule.hpp:277-287`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProducerScheduleChangeExtension {
    pub version: u32,
    pub producers: Vec<ProducerAuthority>,
}

/// `qc_claim_t` (`finality_core.hpp:51-57,245`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct QcClaim {
    pub block_num: u32,
    pub is_strong_qc: bool,
}

/// `finalizer_authority` (`finalizer_authority.hpp:8-15,33`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinalizerAuthority {
    pub description: String,
    pub weight: u64,
    /// Uncompressed little-endian non-Montgomery affine G1 key (96 bytes).
    #[serde(with = "serde_fixed_96")]
    pub public_key: [u8; 96],
}

/// `finalizer_policy_diff` (`finalizer_policy.hpp:15-19,84-85`, `abi.cpp:651-656`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FinalizerPolicyDiff {
    pub generation: u32,
    pub threshold: u64,
    pub remove_indexes: Vec<u16>,
    pub insert_indexes: Vec<(u16, FinalizerAuthority)>,
}

/// `proposer_policy_diff` (`proposer_policy.hpp:14-18,49-50`, `abi.cpp:665-671`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProposerPolicyDiff {
    pub version: u32,
    pub proposal_time: u32,
    pub remove_indexes: Vec<u16>,
    pub insert_indexes: Vec<(u16, ProducerAuthority)>,
}

/// Header extension `2`: Savanna `finality_extension` (`finality_extension.hpp:9-35`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FinalityExtension {
    pub qc_claim: QcClaim,
    pub new_finalizer_policy_diff: Option<FinalizerPolicyDiff>,
    pub new_proposer_policy_diff: Option<ProposerPolicyDiff>,
}

/// Typed decoded `block_header::header_extensions` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeaderExtension {
    ProtocolFeatureActivation(ProtocolFeatureActivation),
    ProducerScheduleChange(ProducerScheduleChangeExtension),
    Finality(FinalityExtension),
    /// Unknown forward-compatible extension preserved verbatim.
    Unknown {
        kind: u16,
        data: Vec<u8>,
    },
}

/// Spring `fc::dynamic_bitset` (`boost::dynamic_bitset<uint8_t>`, `bitutil.hpp:36`, `raw.hpp:577-607`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DynamicBitset {
    /// Logical number of bits in the bitset.
    pub bit_len: u32,
    /// Packed `u8` blocks (`ceil(bit_len / 8)` bytes, LSB-first within each byte).
    pub bytes: Vec<u8>,
}

impl DynamicBitset {
    /// Returns whether bit `index` is set (`false` if out of range).
    #[must_use]
    pub fn get(&self, index: usize) -> bool {
        if index >= self.bit_len as usize {
            return false;
        }
        let byte_idx = index / 8;
        let bit_idx = index % 8;
        self.bytes
            .get(byte_idx)
            .is_some_and(|b| (b & (1u8 << bit_idx)) != 0)
    }

    /// Returns all set bit indices in ascending order.
    #[must_use]
    pub fn set_indices(&self) -> Vec<usize> {
        (0..self.bit_len as usize)
            .filter(|&i| self.get(i))
            .collect()
    }
}

/// `qc_sig_t` (`qc.hpp:65-85`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QcSig {
    pub strong_votes: Option<DynamicBitset>,
    pub weak_votes: Option<DynamicBitset>,
    /// Uncompressed little-endian non-Montgomery affine G2 aggregate signature (192 bytes).
    #[serde(with = "serde_fixed_192")]
    pub sig: [u8; 192],
}

/// `qc_t` (`qc.hpp:87-103`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuorumCertificate {
    pub block_num: u32,
    pub active_policy_sig: QcSig,
    pub pending_policy_sig: Option<QcSig>,
}

/// Signed block extension `2`: `additional_block_signatures_extension` (`block.hpp:55-62,144`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AdditionalBlockSignaturesExtension {
    pub signatures: Vec<OwnedSignature>,
}

/// Signed block extension `3`: Savanna `quorum_certificate_extension` (`block.hpp:64-71,145`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuorumCertificateExtension {
    pub qc: QuorumCertificate,
}

/// Typed decoded `signed_block::block_extensions` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockExtension {
    AdditionalBlockSignatures(AdditionalBlockSignaturesExtension),
    QuorumCertificate(Box<QuorumCertificateExtension>),
    /// Unknown forward-compatible extension preserved verbatim.
    Unknown {
        kind: u16,
        data: Vec<u8>,
    },
}

/// Decodes a `block_header::header_extensions` `(kind, data)` entry into a typed [`HeaderExtension`].
pub fn decode_header_extension(kind: u16, data: &[u8]) -> Result<HeaderExtension> {
    let mut cur = Cursor::new(data);
    let ext = match kind {
        HEADER_EXT_PROTOCOL_FEATURE_ACTIVATION => {
            let features = cur.vec(|c| c.array::<32>("protocol_feature"))?;
            HeaderExtension::ProtocolFeatureActivation(ProtocolFeatureActivation {
                protocol_features: features,
            })
        }
        HEADER_EXT_PRODUCER_SCHEDULE_CHANGE => {
            let version = cur.u32("producer_schedule_change.version")?;
            let producers = cur.vec(decode_producer_authority)?;
            HeaderExtension::ProducerScheduleChange(ProducerScheduleChangeExtension {
                version,
                producers,
            })
        }
        HEADER_EXT_FINALITY => {
            let qc_claim = QcClaim {
                block_num: cur.u32("finality_extension.qc_claim.block_num")?,
                is_strong_qc: cur.bool("finality_extension.qc_claim.is_strong_qc")?,
            };
            let new_finalizer_policy_diff = if cur.bool("new_finalizer_policy_diff?")? {
                Some(decode_finalizer_policy_diff(&mut cur)?)
            } else {
                None
            };
            let new_proposer_policy_diff = if cur.bool("new_proposer_policy_diff?")? {
                Some(decode_proposer_policy_diff(&mut cur)?)
            } else {
                None
            };
            HeaderExtension::Finality(FinalityExtension {
                qc_claim,
                new_finalizer_policy_diff,
                new_proposer_policy_diff,
            })
        }
        _ => {
            return Ok(HeaderExtension::Unknown {
                kind,
                data: data.to_vec(),
            });
        }
    };
    ensure!(
        cur.remaining() == 0,
        "header extension {kind} had {} trailing bytes",
        cur.remaining()
    );
    Ok(ext)
}

/// Encodes a [`HeaderExtension`] back to its `(extension_id, fc_bytes)` pair.
#[must_use]
pub fn encode_header_extension(ext: &HeaderExtension) -> (u16, Vec<u8>) {
    let mut out = Vec::new();
    match ext {
        HeaderExtension::ProtocolFeatureActivation(pfa) => {
            put_varuint(&mut out, pfa.protocol_features.len() as u64);
            for d in &pfa.protocol_features {
                out.extend_from_slice(d);
            }
            (HEADER_EXT_PROTOCOL_FEATURE_ACTIVATION, out)
        }
        HeaderExtension::ProducerScheduleChange(psc) => {
            out.extend_from_slice(&psc.version.to_le_bytes());
            put_varuint(&mut out, psc.producers.len() as u64);
            for p in &psc.producers {
                encode_producer_authority(&mut out, p);
            }
            (HEADER_EXT_PRODUCER_SCHEDULE_CHANGE, out)
        }
        HeaderExtension::Finality(fin) => {
            out.extend_from_slice(&fin.qc_claim.block_num.to_le_bytes());
            out.push(u8::from(fin.qc_claim.is_strong_qc));
            match &fin.new_finalizer_policy_diff {
                Some(diff) => {
                    out.push(1);
                    encode_finalizer_policy_diff(&mut out, diff);
                }
                None => out.push(0),
            }
            match &fin.new_proposer_policy_diff {
                Some(diff) => {
                    out.push(1);
                    encode_proposer_policy_diff(&mut out, diff);
                }
                None => out.push(0),
            }
            (HEADER_EXT_FINALITY, out)
        }
        HeaderExtension::Unknown { kind, data } => (*kind, data.clone()),
    }
}

/// Decodes a `signed_block::block_extensions` `(kind, data)` entry into a typed [`BlockExtension`].
pub fn decode_block_extension(kind: u16, data: &[u8]) -> Result<BlockExtension> {
    let mut cur = Cursor::new(data);
    let ext = match kind {
        BLOCK_EXT_ADDITIONAL_SIGNATURES => {
            let signatures = cur.vec(decode_signature)?;
            BlockExtension::AdditionalBlockSignatures(AdditionalBlockSignaturesExtension {
                signatures,
            })
        }
        BLOCK_EXT_QUORUM_CERTIFICATE => {
            let block_num = cur.u32("qc.block_num")?;
            let active_policy_sig = decode_qc_sig(&mut cur)?;
            let pending_policy_sig = if cur.bool("qc.pending_policy_sig?")? {
                Some(decode_qc_sig(&mut cur)?)
            } else {
                None
            };
            BlockExtension::QuorumCertificate(Box::new(QuorumCertificateExtension {
                qc: QuorumCertificate {
                    block_num,
                    active_policy_sig,
                    pending_policy_sig,
                },
            }))
        }
        _ => {
            return Ok(BlockExtension::Unknown {
                kind,
                data: data.to_vec(),
            });
        }
    };
    ensure!(
        cur.remaining() == 0,
        "block extension {kind} had {} trailing bytes",
        cur.remaining()
    );
    Ok(ext)
}

/// Encodes a [`BlockExtension`] back to its `(extension_id, fc_bytes)` pair.
#[must_use]
pub fn encode_block_extension(ext: &BlockExtension) -> (u16, Vec<u8>) {
    let mut out = Vec::new();
    match ext {
        BlockExtension::AdditionalBlockSignatures(abs) => {
            put_varuint(&mut out, abs.signatures.len() as u64);
            for s in &abs.signatures {
                encode_signature(&mut out, s);
            }
            (BLOCK_EXT_ADDITIONAL_SIGNATURES, out)
        }
        BlockExtension::QuorumCertificate(qce) => {
            out.extend_from_slice(&qce.qc.block_num.to_le_bytes());
            encode_qc_sig(&mut out, &qce.qc.active_policy_sig);
            match &qce.qc.pending_policy_sig {
                Some(sig) => {
                    out.push(1);
                    encode_qc_sig(&mut out, sig);
                }
                None => out.push(0),
            }
            (BLOCK_EXT_QUORUM_CERTIFICATE, out)
        }
        BlockExtension::Unknown { kind, data } => (*kind, data.clone()),
    }
}

pub(crate) fn decode_public_key_cursor(cur: &mut Cursor<'_>) -> Result<OwnedPublicKey> {
    match cur.varuint32("public_key.variant")? {
        0 => Ok(OwnedPublicKey::K1(cur.array::<33>("public_key.k1")?)),
        1 => Ok(OwnedPublicKey::R1(cur.array::<33>("public_key.r1")?)),
        2 => Ok(OwnedPublicKey::WebAuthn {
            point: cur.array::<33>("public_key.wa.point")?,
            user_presence: cur.u8("public_key.wa.user_presence")?,
            rpid: cur.string("public_key.wa.rpid")?,
        }),
        idx => bail!("unknown public_key variant {idx}"),
    }
}

pub(crate) fn encode_public_key(out: &mut Vec<u8>, key: &OwnedPublicKey) {
    match key {
        OwnedPublicKey::K1(k) => {
            put_varuint(out, 0);
            out.extend_from_slice(k);
        }
        OwnedPublicKey::R1(k) => {
            put_varuint(out, 1);
            out.extend_from_slice(k);
        }
        OwnedPublicKey::WebAuthn {
            point,
            user_presence,
            rpid,
        } => {
            put_varuint(out, 2);
            out.extend_from_slice(point);
            out.push(*user_presence);
            put_bytes(out, rpid.as_bytes());
        }
    }
}

fn decode_signature(cur: &mut Cursor<'_>) -> Result<OwnedSignature> {
    match cur.varuint32("signature.variant")? {
        0 => Ok(OwnedSignature::K1(cur.array::<65>("signature.k1")?)),
        1 => Ok(OwnedSignature::R1(cur.array::<65>("signature.r1")?)),
        2 => Ok(OwnedSignature::WebAuthn {
            compact: cur.array::<65>("signature.wa.compact")?,
            auth_data: cur.bytes("signature.wa.auth_data")?,
            client_json: cur.bytes("signature.wa.client_json")?,
        }),
        idx => bail!("unknown signature variant {idx}"),
    }
}

fn encode_signature(out: &mut Vec<u8>, sig: &OwnedSignature) {
    match sig {
        OwnedSignature::K1(s) => {
            put_varuint(out, 0);
            out.extend_from_slice(s);
        }
        OwnedSignature::R1(s) => {
            put_varuint(out, 1);
            out.extend_from_slice(s);
        }
        OwnedSignature::WebAuthn {
            compact,
            auth_data,
            client_json,
        } => {
            put_varuint(out, 2);
            out.extend_from_slice(compact);
            put_bytes(out, auth_data);
            put_bytes(out, client_json);
        }
    }
}

pub(crate) fn decode_producer_authority(cur: &mut Cursor<'_>) -> Result<ProducerAuthority> {
    let producer_name = cur.u64("producer_authority.producer_name")?;
    let variant = cur.varuint32("block_signing_authority.variant")?;
    ensure!(
        variant == 0,
        "unknown block_signing_authority variant {variant}"
    );
    let threshold = cur.u32("block_signing_authority_v0.threshold")?;
    let keys = cur.vec(|c| {
        Ok(KeyWeight {
            key: decode_public_key_cursor(c)?,
            weight: c.u16("key_weight.weight")?,
        })
    })?;
    Ok(ProducerAuthority {
        producer_name,
        authority: BlockSigningAuthority::V0 { threshold, keys },
    })
}

pub(crate) fn encode_producer_authority(out: &mut Vec<u8>, p: &ProducerAuthority) {
    out.extend_from_slice(&p.producer_name.to_le_bytes());
    match &p.authority {
        BlockSigningAuthority::V0 { threshold, keys } => {
            put_varuint(out, 0);
            out.extend_from_slice(&threshold.to_le_bytes());
            put_varuint(out, keys.len() as u64);
            for kw in keys {
                encode_public_key(out, &kw.key);
                out.extend_from_slice(&kw.weight.to_le_bytes());
            }
        }
    }
}

fn decode_finalizer_policy_diff(cur: &mut Cursor<'_>) -> Result<FinalizerPolicyDiff> {
    let generation = cur.u32("finalizer_policy_diff.generation")?;
    let threshold = cur.u64("finalizer_policy_diff.threshold")?;
    let remove_indexes = cur.vec(|c| c.u16("finalizer_policy_diff.remove_index"))?;
    let insert_indexes = cur.vec(|c| {
        let idx = c.u16("finalizer_policy_diff.insert_index")?;
        let description = c.string("finalizer_authority.description")?;
        let weight = c.u64("finalizer_authority.weight")?;
        let key_len = c.varuint32("bls_public_key.len")? as usize;
        ensure!(
            key_len == 96,
            "bls_public_key must be 96 bytes, got {key_len}"
        );
        let public_key = c.array::<96>("bls_public_key")?;
        Ok((
            idx,
            FinalizerAuthority {
                description,
                weight,
                public_key,
            },
        ))
    })?;
    Ok(FinalizerPolicyDiff {
        generation,
        threshold,
        remove_indexes,
        insert_indexes,
    })
}

fn encode_finalizer_policy_diff(out: &mut Vec<u8>, diff: &FinalizerPolicyDiff) {
    out.extend_from_slice(&diff.generation.to_le_bytes());
    out.extend_from_slice(&diff.threshold.to_le_bytes());
    put_varuint(out, diff.remove_indexes.len() as u64);
    for &idx in &diff.remove_indexes {
        out.extend_from_slice(&idx.to_le_bytes());
    }
    put_varuint(out, diff.insert_indexes.len() as u64);
    for (idx, auth) in &diff.insert_indexes {
        out.extend_from_slice(&idx.to_le_bytes());
        put_bytes(out, auth.description.as_bytes());
        out.extend_from_slice(&auth.weight.to_le_bytes());
        put_varuint(out, 96);
        out.extend_from_slice(&auth.public_key);
    }
}

fn decode_proposer_policy_diff(cur: &mut Cursor<'_>) -> Result<ProposerPolicyDiff> {
    let version = cur.u32("proposer_policy_diff.version")?;
    let proposal_time = cur.u32("proposer_policy_diff.proposal_time")?;
    let remove_indexes = cur.vec(|c| c.u16("proposer_policy_diff.remove_index"))?;
    let insert_indexes = cur.vec(|c| {
        let idx = c.u16("proposer_policy_diff.insert_index")?;
        let auth = decode_producer_authority(c)?;
        Ok((idx, auth))
    })?;
    Ok(ProposerPolicyDiff {
        version,
        proposal_time,
        remove_indexes,
        insert_indexes,
    })
}

fn encode_proposer_policy_diff(out: &mut Vec<u8>, diff: &ProposerPolicyDiff) {
    out.extend_from_slice(&diff.version.to_le_bytes());
    out.extend_from_slice(&diff.proposal_time.to_le_bytes());
    put_varuint(out, diff.remove_indexes.len() as u64);
    for &idx in &diff.remove_indexes {
        out.extend_from_slice(&idx.to_le_bytes());
    }
    put_varuint(out, diff.insert_indexes.len() as u64);
    for (idx, auth) in &diff.insert_indexes {
        out.extend_from_slice(&idx.to_le_bytes());
        encode_producer_authority(out, auth);
    }
}

fn decode_dynamic_bitset(cur: &mut Cursor<'_>) -> Result<DynamicBitset> {
    let bit_len = cur.varuint32("dynamic_bitset.size")?;
    let num_bytes = (bit_len as usize).div_ceil(8);
    let bytes = cur.take(num_bytes, "dynamic_bitset.bytes")?.to_vec();
    Ok(DynamicBitset { bit_len, bytes })
}

fn encode_dynamic_bitset(out: &mut Vec<u8>, bs: &DynamicBitset) {
    put_varuint(out, u64::from(bs.bit_len));
    out.extend_from_slice(&bs.bytes);
}

fn decode_qc_sig(cur: &mut Cursor<'_>) -> Result<QcSig> {
    let strong_votes = if cur.bool("qc_sig.strong_votes?")? {
        Some(decode_dynamic_bitset(cur)?)
    } else {
        None
    };
    let weak_votes = if cur.bool("qc_sig.weak_votes?")? {
        Some(decode_dynamic_bitset(cur)?)
    } else {
        None
    };
    let sig_len = cur.varuint32("bls_aggregate_signature.len")? as usize;
    ensure!(
        sig_len == 192,
        "bls_aggregate_signature must be 192 bytes, got {sig_len}"
    );
    let sig = cur.array::<192>("bls_aggregate_signature")?;
    Ok(QcSig {
        strong_votes,
        weak_votes,
        sig,
    })
}

fn encode_qc_sig(out: &mut Vec<u8>, sig: &QcSig) {
    match &sig.strong_votes {
        Some(bs) => {
            out.push(1);
            encode_dynamic_bitset(out, bs);
        }
        None => out.push(0),
    }
    match &sig.weak_votes {
        Some(bs) => {
            out.push(1);
            encode_dynamic_bitset(out, bs);
        }
        None => out.push(0),
    }
    put_varuint(out, 192);
    out.extend_from_slice(&sig.sig);
}

pub(crate) struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub(crate) const fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub(crate) fn take(&mut self, n: usize, ctx: &'static str) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| anyhow!("{ctx}: overflow"))?;
        let slice = self.buf.get(self.pos..end).ok_or_else(|| {
            anyhow!(
                "{ctx}: unexpected EOF (need {n}, have {})",
                self.remaining()
            )
        })?;
        self.pos = end;
        Ok(slice)
    }

    pub(crate) fn array<const N: usize>(&mut self, ctx: &'static str) -> Result<[u8; N]> {
        let s = self.take(N, ctx)?;
        let mut arr = [0u8; N];
        arr.copy_from_slice(s);
        Ok(arr)
    }

    pub(crate) fn u8(&mut self, ctx: &'static str) -> Result<u8> {
        Ok(self.take(1, ctx)?[0])
    }

    pub(crate) fn bool(&mut self, ctx: &'static str) -> Result<bool> {
        match self.u8(ctx)? {
            0 => Ok(false),
            1 => Ok(true),
            other => bail!("{ctx}: invalid bool {other}"),
        }
    }

    pub(crate) fn u16(&mut self, ctx: &'static str) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array::<2>(ctx)?))
    }

    pub(crate) fn u32(&mut self, ctx: &'static str) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array::<4>(ctx)?))
    }

    pub(crate) fn u64(&mut self, ctx: &'static str) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array::<8>(ctx)?))
    }

    pub(crate) fn i64(&mut self, ctx: &'static str) -> Result<i64> {
        Ok(i64::from_le_bytes(self.array::<8>(ctx)?))
    }

    pub(crate) fn u128(&mut self, ctx: &'static str) -> Result<u128> {
        Ok(u128::from_le_bytes(self.array::<16>(ctx)?))
    }

    pub(crate) fn varuint32(&mut self, ctx: &'static str) -> Result<u32> {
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

    pub(crate) fn bytes(&mut self, ctx: &'static str) -> Result<Vec<u8>> {
        let len = self.varuint32(ctx)? as usize;
        ensure!(
            len <= MAX_BYTE_ARRAY,
            "{ctx}: byte slice len {len} exceeds MAX_SIZE_OF_BYTE_ARRAYS"
        );
        Ok(self.take(len, ctx)?.to_vec())
    }

    pub(crate) fn string(&mut self, ctx: &'static str) -> Result<String> {
        let bytes = self.bytes(ctx)?;
        String::from_utf8(bytes).map_err(|_| anyhow!("{ctx}: invalid UTF-8"))
    }

    pub(crate) fn vec<T>(&mut self, mut f: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let count = self.varuint32("vec.len")? as usize;
        let mut out = Vec::with_capacity(count.min(self.remaining()));
        for _ in 0..count {
            out.push(f(self)?);
        }
        Ok(out)
    }
}

pub(crate) fn put_varuint(out: &mut Vec<u8>, mut v: u64) {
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

pub(crate) fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_varuint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_all_header_extensions() {
        let pfa = HeaderExtension::ProtocolFeatureActivation(ProtocolFeatureActivation {
            protocol_features: vec![[0xaa; 32], [0xbb; 32]],
        });
        let (k, b) = encode_header_extension(&pfa);
        assert_eq!(k, HEADER_EXT_PROTOCOL_FEATURE_ACTIVATION);
        assert_eq!(decode_header_extension(k, &b).unwrap(), pfa);

        let prod_auth = ProducerAuthority {
            producer_name: 0x5530_ea00_0000_0000,
            authority: BlockSigningAuthority::V0 {
                threshold: 1,
                keys: vec![KeyWeight {
                    key: OwnedPublicKey::K1([0x02; 33]),
                    weight: 1,
                }],
            },
        };
        let psc = HeaderExtension::ProducerScheduleChange(ProducerScheduleChangeExtension {
            version: 42,
            producers: vec![prod_auth.clone()],
        });
        let (k, b) = encode_header_extension(&psc);
        assert_eq!(k, HEADER_EXT_PRODUCER_SCHEDULE_CHANGE);
        assert_eq!(decode_header_extension(k, &b).unwrap(), psc);

        let fin = HeaderExtension::Finality(FinalityExtension {
            qc_claim: QcClaim {
                block_num: 1_000_001,
                is_strong_qc: true,
            },
            new_finalizer_policy_diff: Some(FinalizerPolicyDiff {
                generation: 7,
                threshold: 15,
                remove_indexes: vec![1, 3],
                insert_indexes: vec![(
                    2,
                    FinalizerAuthority {
                        description: "fin-new".to_owned(),
                        weight: 1,
                        public_key: [0x77; 96],
                    },
                )],
            }),
            new_proposer_policy_diff: Some(ProposerPolicyDiff {
                version: 43,
                proposal_time: 777_777,
                remove_indexes: vec![0],
                insert_indexes: vec![(0, prod_auth)],
            }),
        });
        let (k, b) = encode_header_extension(&fin);
        assert_eq!(k, HEADER_EXT_FINALITY);
        assert_eq!(decode_header_extension(k, &b).unwrap(), fin);
    }

    #[test]
    fn round_trips_all_block_extensions_and_bitset() {
        let add_sigs =
            BlockExtension::AdditionalBlockSignatures(AdditionalBlockSignaturesExtension {
                signatures: vec![
                    OwnedSignature::K1([0x11; 65]),
                    OwnedSignature::R1([0x22; 65]),
                    OwnedSignature::WebAuthn {
                        compact: [0x33; 65],
                        auth_data: vec![1, 2, 3],
                        client_json: b"{}".to_vec(),
                    },
                ],
            });
        let (k, b) = encode_block_extension(&add_sigs);
        assert_eq!(k, BLOCK_EXT_ADDITIONAL_SIGNATURES);
        assert_eq!(decode_block_extension(k, &b).unwrap(), add_sigs);

        let bs = DynamicBitset {
            bit_len: 21,
            bytes: vec![0b0000_0101, 0b0000_0010, 0b0001_0000], // bits 0, 2, 9, 20
        };
        assert_eq!(bs.set_indices(), vec![0, 2, 9, 20]);

        let qc = BlockExtension::QuorumCertificate(Box::new(QuorumCertificateExtension {
            qc: QuorumCertificate {
                block_num: 1_000_000,
                active_policy_sig: QcSig {
                    strong_votes: Some(bs),
                    weak_votes: None,
                    sig: [0x99; 192],
                },
                pending_policy_sig: Some(QcSig {
                    strong_votes: None,
                    weak_votes: Some(DynamicBitset {
                        bit_len: 5,
                        bytes: vec![0b0001_1111],
                    }),
                    sig: [0x88; 192],
                }),
            },
        }));
        let (k, b) = encode_block_extension(&qc);
        assert_eq!(k, BLOCK_EXT_QUORUM_CERTIFICATE);
        assert_eq!(decode_block_extension(k, &b).unwrap(), qc);
    }
}
