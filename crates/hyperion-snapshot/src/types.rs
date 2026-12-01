//! Typed Rust representations and `fc::raw` decoders/encoders for all **25**
//! Spring v8 portable snapshot sections (`AntelopeIO/spring` `e6a99f68b`).

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::error::SnapshotError;
use crate::wire::{BinReader, BinWriter};

mod serde_fixed_33 {
    use super::*;

    pub fn serialize<S: Serializer>(val: &[u8; 33], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(val)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 33], D::Error> {
        let v = Vec::<u8>::deserialize(d)?;
        v.try_into()
            .map_err(|_| de::Error::custom("expected exactly 33 bytes"))
    }
}

mod serde_fixed_65 {
    use super::*;

    pub fn serialize<S: Serializer>(val: &[u8; 65], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(val)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 65], D::Error> {
        let v = Vec::<u8>::deserialize(d)?;
        v.try_into()
            .map_err(|_| de::Error::custom("expected exactly 65 bytes"))
    }
}

mod serde_fixed_96 {
    use super::*;

    pub fn serialize<S: Serializer>(val: &[u8; 96], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(val)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 96], D::Error> {
        let v = Vec::<u8>::deserialize(d)?;
        v.try_into()
            .map_err(|_| de::Error::custom("expected exactly 96 bytes"))
    }
}

/// `eosio::chain::chain_snapshot_header` (`chain_snapshot.hpp:54`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainSnapshotHeader {
    /// Snapshot schema version (`8` for Spring 1.0.1+ / 1.2.x / 1.3.x).
    pub version: u32,
}

impl ChainSnapshotHeader {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            version: r.read_u32("chain_snapshot_header.version")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.version);
    }
}

/// `fc::crypto::public_key` (`K1 = 0`, `R1 = 1`, `WebAuthn = 2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublicKey {
    /// 33-byte compressed secp256k1 point.
    K1(#[serde(with = "serde_fixed_33")] [u8; 33]),
    /// 33-byte compressed secp256r1 point.
    R1(#[serde(with = "serde_fixed_33")] [u8; 33]),
    /// WebAuthn public key (33-byte P-256 point + user presence + RPID string).
    WebAuthn {
        #[serde(with = "serde_fixed_33")]
        point: [u8; 33],
        user_presence: u8,
        rpid: String,
    },
}

impl PublicKey {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        match r.read_varuint32()? {
            0 => Ok(Self::K1(r.read_array::<33>("public_key.k1")?)),
            1 => Ok(Self::R1(r.read_array::<33>("public_key.r1")?)),
            2 => Ok(Self::WebAuthn {
                point: r.read_array::<33>("public_key.wa.point")?,
                user_presence: r.read_u8("public_key.wa.user_presence")?,
                rpid: r.read_string("public_key.wa.rpid")?,
            }),
            index => Err(SnapshotError::UnknownVariant {
                type_name: "public_key",
                index,
            }),
        }
    }

    pub fn encode(&self, w: &mut BinWriter) {
        match self {
            Self::K1(k) => {
                w.write_varuint32(0);
                w.write_raw(k);
            }
            Self::R1(k) => {
                w.write_varuint32(1);
                w.write_raw(k);
            }
            Self::WebAuthn {
                point,
                user_presence,
                rpid,
            } => {
                w.write_varuint32(2);
                w.write_raw(point);
                w.write_u8(*user_presence);
                w.write_string(rpid);
            }
        }
    }
}

/// `fc::crypto::signature` (`K1 = 0`, `R1 = 1`, `WebAuthn = 2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Signature {
    K1(#[serde(with = "serde_fixed_65")] [u8; 65]),
    R1(#[serde(with = "serde_fixed_65")] [u8; 65]),
    WebAuthn {
        #[serde(with = "serde_fixed_65")]
        compact: [u8; 65],
        auth_data: Vec<u8>,
        client_json: Vec<u8>,
    },
}

impl Signature {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        match r.read_varuint32()? {
            0 => Ok(Self::K1(r.read_array::<65>("signature.k1")?)),
            1 => Ok(Self::R1(r.read_array::<65>("signature.r1")?)),
            2 => Ok(Self::WebAuthn {
                compact: r.read_array::<65>("signature.wa.compact")?,
                auth_data: r.read_bytes("signature.wa.auth_data")?,
                client_json: r.read_bytes("signature.wa.client_json")?,
            }),
            index => Err(SnapshotError::UnknownVariant {
                type_name: "signature",
                index,
            }),
        }
    }

    pub fn encode(&self, w: &mut BinWriter) {
        match self {
            Self::K1(s) => {
                w.write_varuint32(0);
                w.write_raw(s);
            }
            Self::R1(s) => {
                w.write_varuint32(1);
                w.write_raw(s);
            }
            Self::WebAuthn {
                compact,
                auth_data,
                client_json,
            } => {
                w.write_varuint32(2);
                w.write_raw(compact);
                w.write_bytes(auth_data);
                w.write_bytes(client_json);
            }
        }
    }
}

/// Generic header/block extension entry (`pair<uint16_t, vector<char>>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extension {
    pub kind: u16,
    pub data: Vec<u8>,
}

impl Extension {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            kind: r.read_u16("extension.kind")?,
            data: r.read_bytes("extension.data")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u16(self.kind);
        w.write_bytes(&self.data);
    }
}

/// Legacy `producer_key` (`producer_schedule.hpp:15-25`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProducerKey {
    pub producer_name: u64,
    pub block_signing_key: PublicKey,
}

impl ProducerKey {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            producer_name: r.read_u64("producer_key.producer_name")?,
            block_signing_key: PublicKey::decode(r)?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.producer_name);
        self.block_signing_key.encode(w);
    }
}

/// Legacy `producer_schedule_type` (`producer_schedule.hpp:30-47`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProducerSchedule {
    pub version: u32,
    pub producers: Vec<ProducerKey>,
}

impl ProducerSchedule {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            version: r.read_u32("producer_schedule.version")?,
            producers: r.read_vec(ProducerKey::decode)?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.version);
        w.write_vec(&self.producers, |w, p| p.encode(w));
    }
}

/// `key_weight` (`authority.hpp:95-100`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyWeight {
    pub key: PublicKey,
    pub weight: u16,
}

impl KeyWeight {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            key: PublicKey::decode(r)?,
            weight: r.read_u16("key_weight.weight")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        self.key.encode(w);
        w.write_u16(self.weight);
    }
}

/// `block_signing_authority` (`std::variant<block_signing_authority_v0>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockSigningAuthority {
    V0 {
        threshold: u32,
        keys: Vec<KeyWeight>,
    },
}

impl BlockSigningAuthority {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        match r.read_varuint32()? {
            0 => Ok(Self::V0 {
                threshold: r.read_u32("block_signing_authority_v0.threshold")?,
                keys: r.read_vec(KeyWeight::decode)?,
            }),
            index => Err(SnapshotError::UnknownVariant {
                type_name: "block_signing_authority",
                index,
            }),
        }
    }

    pub fn encode(&self, w: &mut BinWriter) {
        match self {
            Self::V0 { threshold, keys } => {
                w.write_varuint32(0);
                w.write_u32(*threshold);
                w.write_vec(keys, |w, k| k.encode(w));
            }
        }
    }
}

/// `producer_authority` (`producer_schedule.hpp`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProducerAuthority {
    pub producer_name: u64,
    pub authority: BlockSigningAuthority,
}

impl ProducerAuthority {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            producer_name: r.read_u64("producer_authority.producer_name")?,
            authority: BlockSigningAuthority::decode(r)?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.producer_name);
        self.authority.encode(w);
    }
}

/// `producer_authority_schedule` (`producer_schedule.hpp`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProducerAuthoritySchedule {
    pub version: u32,
    pub producers: Vec<ProducerAuthority>,
}

impl ProducerAuthoritySchedule {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            version: r.read_u32("producer_authority_schedule.version")?,
            producers: r.read_vec(ProducerAuthority::decode)?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.version);
        w.write_vec(&self.producers, |w, p| p.encode(w));
    }
}

/// `eosio::chain::block_header` (`block_header.hpp:115-118`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BlockHeader {
    pub timestamp: u32,
    pub producer: u64,
    pub confirmed: u16,
    pub previous: [u8; 32],
    pub transaction_mroot: [u8; 32],
    pub action_mroot: [u8; 32],
    pub schedule_version: u32,
    pub new_producers: Option<ProducerSchedule>,
    pub header_extensions: Vec<Extension>,
}

impl BlockHeader {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            timestamp: r.read_u32("block_header.timestamp")?,
            producer: r.read_u64("block_header.producer")?,
            confirmed: r.read_u16("block_header.confirmed")?,
            previous: r.read_array::<32>("block_header.previous")?,
            transaction_mroot: r.read_array::<32>("block_header.transaction_mroot")?,
            action_mroot: r.read_array::<32>("block_header.action_mroot")?,
            schedule_version: r.read_u32("block_header.schedule_version")?,
            new_producers: r.read_opt("block_header.new_producers", ProducerSchedule::decode)?,
            header_extensions: r.read_vec(Extension::decode)?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.timestamp);
        w.write_u64(self.producer);
        w.write_u16(self.confirmed);
        w.write_raw(&self.previous);
        w.write_raw(&self.transaction_mroot);
        w.write_raw(&self.action_mroot);
        w.write_u32(self.schedule_version);
        w.write_opt(self.new_producers.as_ref(), |w, p| p.encode(w));
        w.write_vec(&self.header_extensions, |w, e| e.encode(w));
    }
}

/// `eosio::chain::qc_link` (`finality_core.hpp:44-49,244`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct QcLink {
    pub source_block_num: u32,
    pub target_block_num: u32,
    pub is_link_strong: bool,
}

impl QcLink {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            source_block_num: r.read_u32("qc_link.source_block_num")?,
            target_block_num: r.read_u32("qc_link.target_block_num")?,
            is_link_strong: r.read_bool("qc_link.is_link_strong")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.source_block_num);
        w.write_u32(self.target_block_num);
        w.write_bool(self.is_link_strong);
    }
}

/// `eosio::chain::block_ref` (`finality_core.hpp:11-34,242`, v8 includes policy generations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BlockRef {
    pub block_id: [u8; 32],
    pub timestamp: u32,
    pub finality_digest: [u8; 32],
    pub active_policy_generation: u32,
    pub pending_policy_generation: u32,
}

impl BlockRef {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            block_id: r.read_array::<32>("block_ref.block_id")?,
            timestamp: r.read_u32("block_ref.timestamp")?,
            finality_digest: r.read_array::<32>("block_ref.finality_digest")?,
            active_policy_generation: r.read_u32("block_ref.active_policy_generation")?,
            pending_policy_generation: r.read_u32("block_ref.pending_policy_generation")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_raw(&self.block_id);
        w.write_u32(self.timestamp);
        w.write_raw(&self.finality_digest);
        w.write_u32(self.active_policy_generation);
        w.write_u32(self.pending_policy_generation);
    }
}

/// `eosio::chain::finality_core` (`finality_core.hpp:66-72,247`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FinalityCore {
    pub links: Vec<QcLink>,
    pub refs: Vec<BlockRef>,
    pub genesis_timestamp: u32,
}

impl FinalityCore {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            links: r.read_vec(QcLink::decode)?,
            refs: r.read_vec(BlockRef::decode)?,
            genesis_timestamp: r.read_u32("finality_core.genesis_timestamp")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_vec(&self.links, |w, l| l.encode(w));
        w.write_vec(&self.refs, |w, b| b.encode(w));
        w.write_u32(self.genesis_timestamp);
    }
}

/// `eosio::chain::finalizer_authority` (`finalizer_authority.hpp:8-15,33`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinalizerAuthority {
    pub description: String,
    pub weight: u64,
    /// Uncompressed little-endian non-Montgomery affine G1 point (96 bytes).
    #[serde(with = "serde_fixed_96")]
    pub public_key: [u8; 96],
}

impl FinalizerAuthority {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            description: r.read_string("finalizer_authority.description")?,
            weight: r.read_u64("finalizer_authority.weight")?,
            public_key: r.read_bls_public_key()?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_string(&self.description);
        w.write_u64(self.weight);
        w.write_bls_public_key(&self.public_key);
    }
}

/// `eosio::chain::finalizer_policy` (`finalizer_policy.hpp:21-25,83`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FinalizerPolicy {
    pub generation: u32,
    pub threshold: u64,
    pub finalizers: Vec<FinalizerAuthority>,
}

impl FinalizerPolicy {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            generation: r.read_u32("finalizer_policy.generation")?,
            threshold: r.read_u64("finalizer_policy.threshold")?,
            finalizers: r.read_vec(FinalizerAuthority::decode)?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.generation);
        w.write_u64(self.threshold);
        w.write_vec(&self.finalizers, |w, f| f.encode(w));
    }
}

/// `eosio::chain::proposer_policy` (`proposer_policy.hpp:20-24,48`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProposerPolicy {
    pub proposal_time: u32,
    pub proposer_schedule: ProducerAuthoritySchedule,
}

impl ProposerPolicy {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            proposal_time: r.read_u32("proposer_policy.proposal_time")?,
            proposer_schedule: ProducerAuthoritySchedule::decode(r)?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.proposal_time);
        self.proposer_schedule.encode(w);
    }
}

/// `eosio::chain::incremental_merkle_tree` (`incremental_merkle.hpp:88-97`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct IncrementalMerkleTree {
    pub mask: u64,
    pub trees: Vec<[u8; 32]>,
}

impl IncrementalMerkleTree {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            mask: r.read_u64("incremental_merkle_tree.mask")?,
            trees: r.read_vec(|r| r.read_array::<32>("incremental_merkle_tree.tree"))?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.mask);
        w.write_vec(&self.trees, |w, d| w.write_raw(d));
    }
}

/// `eosio::chain::valid_t` (`block_state.hpp:45-50,206`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ValidState {
    pub validation_tree: IncrementalMerkleTree,
    pub validation_mroots: Vec<[u8; 32]>,
}

impl ValidState {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            validation_tree: IncrementalMerkleTree::decode(r)?,
            validation_mroots: r.read_vec(|r| r.read_array::<32>("valid_t.validation_mroot"))?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        self.validation_tree.encode(w);
        w.write_vec(&self.validation_mroots, |w, d| w.write_raw(d));
    }
}

/// `snapshot_detail::snapshot_block_state_v8` (`snapshot_detail.hpp:99-139,201-217`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BlockStateV8 {
    pub block_id: [u8; 32],
    pub header: BlockHeader,
    pub activated_protocol_features: Option<Vec<[u8; 32]>>,
    pub core: FinalityCore,
    pub active_finalizer_policy: Option<FinalizerPolicy>,
    pub active_proposer_policy: Option<ProposerPolicy>,
    pub latest_proposed_proposer_policy: Option<ProposerPolicy>,
    pub latest_pending_proposer_policy: Option<ProposerPolicy>,
    pub proposed_finalizer_policies: Vec<(u32, Option<FinalizerPolicy>)>,
    pub pending_finalizer_policy: Option<(u32, Option<FinalizerPolicy>)>,
    pub latest_qc_claim_block_active_finalizer_policy: Option<FinalizerPolicy>,
    pub finalizer_policy_generation: u32,
    pub last_pending_finalizer_policy_digest: [u8; 32],
    pub last_pending_finalizer_policy_start_timestamp: u32,
    pub valid: Option<ValidState>,
}

impl BlockStateV8 {
    /// Returns the block number embedded in the big-endian prefix of `block_id`.
    #[must_use]
    pub const fn block_num(&self) -> u32 {
        u32::from_be_bytes([
            self.block_id[0],
            self.block_id[1],
            self.block_id[2],
            self.block_id[3],
        ])
    }

    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        let block_id = r.read_array::<32>("block_state_v8.block_id")?;
        let header = BlockHeader::decode(r)?;
        let activated_protocol_features = r
            .read_opt("block_state_v8.activated_protocol_features", |r| {
                r.read_vec(|r| r.read_array::<32>("activated_protocol_feature"))
            })?;
        let core = FinalityCore::decode(r)?;
        let active_finalizer_policy = r.read_opt(
            "block_state_v8.active_finalizer_policy",
            FinalizerPolicy::decode,
        )?;
        let active_proposer_policy = r.read_opt(
            "block_state_v8.active_proposer_policy",
            ProposerPolicy::decode,
        )?;
        let latest_proposed_proposer_policy = r.read_opt(
            "block_state_v8.latest_proposed_proposer_policy",
            ProposerPolicy::decode,
        )?;
        let latest_pending_proposer_policy = r.read_opt(
            "block_state_v8.latest_pending_proposer_policy",
            ProposerPolicy::decode,
        )?;
        let proposed_finalizer_policies = r.read_vec(|r| {
            let block_num = r.read_u32("proposed_finalizer_policy.block_num")?;
            let policy = r.read_opt("proposed_finalizer_policy.policy", FinalizerPolicy::decode)?;
            Ok((block_num, policy))
        })?;
        let pending_finalizer_policy =
            r.read_opt("block_state_v8.pending_finalizer_policy", |r| {
                let block_num = r.read_u32("pending_finalizer_policy.block_num")?;
                let policy =
                    r.read_opt("pending_finalizer_policy.policy", FinalizerPolicy::decode)?;
                Ok((block_num, policy))
            })?;
        let latest_qc_claim_block_active_finalizer_policy = r.read_opt(
            "block_state_v8.latest_qc_claim_block_active_finalizer_policy",
            FinalizerPolicy::decode,
        )?;
        let finalizer_policy_generation =
            r.read_u32("block_state_v8.finalizer_policy_generation")?;
        let last_pending_finalizer_policy_digest =
            r.read_array::<32>("block_state_v8.last_pending_finalizer_policy_digest")?;
        let last_pending_finalizer_policy_start_timestamp =
            r.read_u32("block_state_v8.last_pending_finalizer_policy_start_timestamp")?;
        let valid = r.read_opt("block_state_v8.valid", ValidState::decode)?;

        Ok(Self {
            block_id,
            header,
            activated_protocol_features,
            core,
            active_finalizer_policy,
            active_proposer_policy,
            latest_proposed_proposer_policy,
            latest_pending_proposer_policy,
            proposed_finalizer_policies,
            pending_finalizer_policy,
            latest_qc_claim_block_active_finalizer_policy,
            finalizer_policy_generation,
            last_pending_finalizer_policy_digest,
            last_pending_finalizer_policy_start_timestamp,
            valid,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_raw(&self.block_id);
        self.header.encode(w);
        w.write_opt(self.activated_protocol_features.as_ref(), |w, feats| {
            w.write_vec(feats, |w, d| w.write_raw(d));
        });
        self.core.encode(w);
        w.write_opt(self.active_finalizer_policy.as_ref(), |w, p| p.encode(w));
        w.write_opt(self.active_proposer_policy.as_ref(), |w, p| p.encode(w));
        w.write_opt(self.latest_proposed_proposer_policy.as_ref(), |w, p| {
            p.encode(w)
        });
        w.write_opt(self.latest_pending_proposer_policy.as_ref(), |w, p| {
            p.encode(w)
        });
        w.write_vec(&self.proposed_finalizer_policies, |w, (bn, pol)| {
            w.write_u32(*bn);
            w.write_opt(pol.as_ref(), |w, p| p.encode(w));
        });
        w.write_opt(self.pending_finalizer_policy.as_ref(), |w, (bn, pol)| {
            w.write_u32(*bn);
            w.write_opt(pol.as_ref(), |w, p| p.encode(w));
        });
        w.write_opt(
            self.latest_qc_claim_block_active_finalizer_policy.as_ref(),
            |w, p| p.encode(w),
        );
        w.write_u32(self.finalizer_policy_generation);
        w.write_raw(&self.last_pending_finalizer_policy_digest);
        w.write_u32(self.last_pending_finalizer_policy_start_timestamp);
        w.write_opt(self.valid.as_ref(), |w, v| v.encode(w));
    }
}

/// Legacy `snapshot_block_header_state_legacy_v3` present inside `snapshot_block_state_data_v8::bs_l`
/// only for pre-Savanna or mid-Savanna-transition v8 snapshots (`snapshot_detail.hpp:49-91,184-199`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockHeaderStateLegacyV3 {
    pub block_num: u32,
    pub dpos_proposed_irreversible_blocknum: u32,
    pub dpos_irreversible_blocknum: u32,
    pub active_schedule: ProducerAuthoritySchedule,
    pub blockroot_merkle_active_nodes: Vec<[u8; 32]>,
    pub blockroot_merkle_node_count: u64,
    pub producer_to_last_produced: Vec<(u64, u32)>,
    pub producer_to_last_implied_irb: Vec<(u64, u32)>,
    pub valid_block_signing_authority: BlockSigningAuthority,
    pub confirm_count: Vec<u8>,
    pub id: [u8; 32],
    pub header: BlockHeader,
    pub producer_signature: Signature,
    pub pending_schedule_lib_num: u32,
    pub pending_schedule_hash: [u8; 32],
    pub pending_schedule: ProducerAuthoritySchedule,
    pub activated_protocol_features: Option<Vec<[u8; 32]>>,
    pub additional_signatures: Vec<Signature>,
}

impl BlockHeaderStateLegacyV3 {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        let block_num = r.read_u32("legacy_v3.block_num")?;
        let dpos_proposed_irreversible_blocknum =
            r.read_u32("legacy_v3.dpos_proposed_irreversible_blocknum")?;
        let dpos_irreversible_blocknum = r.read_u32("legacy_v3.dpos_irreversible_blocknum")?;
        let active_schedule = ProducerAuthoritySchedule::decode(r)?;
        let blockroot_merkle_active_nodes =
            r.read_vec(|r| r.read_array::<32>("legacy_v3.blockroot_node"))?;
        let blockroot_merkle_node_count = r.read_u64("legacy_v3.blockroot_node_count")?;
        let producer_to_last_produced = r.read_vec(|r| {
            Ok((
                r.read_u64("legacy_v3.p2lp.name")?,
                r.read_u32("legacy_v3.p2lp.num")?,
            ))
        })?;
        let producer_to_last_implied_irb = r.read_vec(|r| {
            Ok((
                r.read_u64("legacy_v3.p2li.name")?,
                r.read_u32("legacy_v3.p2li.num")?,
            ))
        })?;
        let valid_block_signing_authority = BlockSigningAuthority::decode(r)?;
        let confirm_count = r.read_bytes("legacy_v3.confirm_count")?;
        let id = r.read_array::<32>("legacy_v3.id")?;
        let header = BlockHeader::decode(r)?;
        let producer_signature = Signature::decode(r)?;
        let pending_schedule_lib_num = r.read_u32("legacy_v3.pending_schedule_lib_num")?;
        let pending_schedule_hash = r.read_array::<32>("legacy_v3.pending_schedule_hash")?;
        let pending_schedule = ProducerAuthoritySchedule::decode(r)?;
        let activated_protocol_features = r
            .read_opt("legacy_v3.activated_protocol_features", |r| {
                r.read_vec(|r| r.read_array::<32>("legacy_v3.activated_feature"))
            })?;
        let additional_signatures = r.read_vec(Signature::decode)?;

        Ok(Self {
            block_num,
            dpos_proposed_irreversible_blocknum,
            dpos_irreversible_blocknum,
            active_schedule,
            blockroot_merkle_active_nodes,
            blockroot_merkle_node_count,
            producer_to_last_produced,
            producer_to_last_implied_irb,
            valid_block_signing_authority,
            confirm_count,
            id,
            header,
            producer_signature,
            pending_schedule_lib_num,
            pending_schedule_hash,
            pending_schedule,
            activated_protocol_features,
            additional_signatures,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.block_num);
        w.write_u32(self.dpos_proposed_irreversible_blocknum);
        w.write_u32(self.dpos_irreversible_blocknum);
        self.active_schedule.encode(w);
        w.write_vec(&self.blockroot_merkle_active_nodes, |w, d| w.write_raw(d));
        w.write_u64(self.blockroot_merkle_node_count);
        w.write_vec(&self.producer_to_last_produced, |w, (k, v)| {
            w.write_u64(*k);
            w.write_u32(*v);
        });
        w.write_vec(&self.producer_to_last_implied_irb, |w, (k, v)| {
            w.write_u64(*k);
            w.write_u32(*v);
        });
        self.valid_block_signing_authority.encode(w);
        w.write_bytes(&self.confirm_count);
        w.write_raw(&self.id);
        self.header.encode(w);
        self.producer_signature.encode(w);
        w.write_u32(self.pending_schedule_lib_num);
        w.write_raw(&self.pending_schedule_hash);
        self.pending_schedule.encode(w);
        w.write_opt(self.activated_protocol_features.as_ref(), |w, feats| {
            w.write_vec(feats, |w, d| w.write_raw(d));
        });
        w.write_vec(&self.additional_signatures, |w, s| s.encode(w));
    }
}

/// `snapshot_detail::snapshot_block_state_data_v8` (`eosio::chain::block_state`, `snapshot_detail.hpp:141-157`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BlockStateDataV8 {
    /// Legacy block header state (`Some` on pre-Savanna or mid-transition v8 snapshots).
    pub legacy: Option<BlockHeaderStateLegacyV3>,
    /// Savanna block state (`Some` on all post-Savanna v8 snapshots).
    pub savanna: Option<BlockStateV8>,
}

impl BlockStateDataV8 {
    /// Returns the snapshot's head block number from Savanna or legacy block state.
    #[must_use]
    pub fn block_num(&self) -> Option<u32> {
        self.savanna
            .as_ref()
            .map(BlockStateV8::block_num)
            .or_else(|| self.legacy.as_ref().map(|l| l.block_num))
    }

    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        let legacy = r.read_opt("block_state_data_v8.bs_l", BlockHeaderStateLegacyV3::decode)?;
        let savanna = r.read_opt("block_state_data_v8.bs", BlockStateV8::decode)?;
        Ok(Self { legacy, savanna })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_opt(self.legacy.as_ref(), |w, l| l.encode(w));
        w.write_opt(self.savanna.as_ref(), |w, s| s.encode(w));
    }
}

/// `eosio::chain::account_object` (`account_object.hpp:107`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountRow {
    pub name: u64,
    pub creation_date: u32,
    pub abi: Vec<u8>,
}

impl AccountRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            name: r.read_u64("account.name")?,
            creation_date: r.read_u32("account.creation_date")?,
            abi: r.read_bytes("account.abi")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.name);
        w.write_u32(self.creation_date);
        w.write_bytes(&self.abi);
    }
}

/// `eosio::chain::account_metadata_object` (`account_object.hpp:55-65,108-109`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountMetadataRow {
    pub name: u64,
    pub recv_sequence: u64,
    pub auth_sequence: u64,
    pub code_sequence: u64,
    pub abi_sequence: u64,
    pub code_hash: [u8; 32],
    pub last_code_update: i64,
    pub flags: u32,
    pub vm_type: u8,
    pub vm_version: u8,
}

impl AccountMetadataRow {
    /// Returns `true` if bit 0 (`privileged`) is set in `flags`.
    #[must_use]
    pub const fn is_privileged(&self) -> bool {
        (self.flags & 1) != 0
    }

    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            name: r.read_u64("account_metadata.name")?,
            recv_sequence: r.read_u64("account_metadata.recv_sequence")?,
            auth_sequence: r.read_u64("account_metadata.auth_sequence")?,
            code_sequence: r.read_u64("account_metadata.code_sequence")?,
            abi_sequence: r.read_u64("account_metadata.abi_sequence")?,
            code_hash: r.read_array::<32>("account_metadata.code_hash")?,
            last_code_update: r.read_i64("account_metadata.last_code_update")?,
            flags: r.read_u32("account_metadata.flags")?,
            vm_type: r.read_u8("account_metadata.vm_type")?,
            vm_version: r.read_u8("account_metadata.vm_version")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.name);
        w.write_u64(self.recv_sequence);
        w.write_u64(self.auth_sequence);
        w.write_u64(self.code_sequence);
        w.write_u64(self.abi_sequence);
        w.write_raw(&self.code_hash);
        w.write_i64(self.last_code_update);
        w.write_u32(self.flags);
        w.write_u8(self.vm_type);
        w.write_u8(self.vm_version);
    }
}

/// `eosio::chain::account_ram_correction_object` (`account_object.hpp:83-90,110`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountRamCorrectionRow {
    pub name: u64,
    pub ram_correction: u64,
}

impl AccountRamCorrectionRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            name: r.read_u64("account_ram_correction.name")?,
            ram_correction: r.read_u64("account_ram_correction.ram_correction")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.name);
        w.write_u64(self.ram_correction);
    }
}

/// `eosio::chain::chain_config` (`chain_config_v1`, `chain_config.hpp:40-58,201-216`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ChainConfig {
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
    pub max_action_return_value_size: u32,
}

impl ChainConfig {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            max_block_net_usage: r.read_u64("chain_config.max_block_net_usage")?,
            target_block_net_usage_pct: r.read_u32("chain_config.target_block_net_usage_pct")?,
            max_transaction_net_usage: r.read_u32("chain_config.max_transaction_net_usage")?,
            base_per_transaction_net_usage: r
                .read_u32("chain_config.base_per_transaction_net_usage")?,
            net_usage_leeway: r.read_u32("chain_config.net_usage_leeway")?,
            context_free_discount_net_usage_num: r
                .read_u32("chain_config.context_free_discount_net_usage_num")?,
            context_free_discount_net_usage_den: r
                .read_u32("chain_config.context_free_discount_net_usage_den")?,
            max_block_cpu_usage: r.read_u32("chain_config.max_block_cpu_usage")?,
            target_block_cpu_usage_pct: r.read_u32("chain_config.target_block_cpu_usage_pct")?,
            max_transaction_cpu_usage: r.read_u32("chain_config.max_transaction_cpu_usage")?,
            min_transaction_cpu_usage: r.read_u32("chain_config.min_transaction_cpu_usage")?,
            max_transaction_lifetime: r.read_u32("chain_config.max_transaction_lifetime")?,
            deferred_trx_expiration_window: r
                .read_u32("chain_config.deferred_trx_expiration_window")?,
            max_transaction_delay: r.read_u32("chain_config.max_transaction_delay")?,
            max_inline_action_size: r.read_u32("chain_config.max_inline_action_size")?,
            max_inline_action_depth: r.read_u16("chain_config.max_inline_action_depth")?,
            max_authority_depth: r.read_u16("chain_config.max_authority_depth")?,
            max_action_return_value_size: r
                .read_u32("chain_config.max_action_return_value_size")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.max_block_net_usage);
        w.write_u32(self.target_block_net_usage_pct);
        w.write_u32(self.max_transaction_net_usage);
        w.write_u32(self.base_per_transaction_net_usage);
        w.write_u32(self.net_usage_leeway);
        w.write_u32(self.context_free_discount_net_usage_num);
        w.write_u32(self.context_free_discount_net_usage_den);
        w.write_u32(self.max_block_cpu_usage);
        w.write_u32(self.target_block_cpu_usage_pct);
        w.write_u32(self.max_transaction_cpu_usage);
        w.write_u32(self.min_transaction_cpu_usage);
        w.write_u32(self.max_transaction_lifetime);
        w.write_u32(self.deferred_trx_expiration_window);
        w.write_u32(self.max_transaction_delay);
        w.write_u32(self.max_inline_action_size);
        w.write_u16(self.max_inline_action_depth);
        w.write_u16(self.max_authority_depth);
        w.write_u32(self.max_action_return_value_size);
    }
}

/// `eosio::chain::wasm_config` (all 11 consensus WASM limits, `wasm_config.hpp:43-53`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WasmConfig {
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

impl WasmConfig {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            max_mutable_global_bytes: r.read_u32("wasm_config.max_mutable_global_bytes")?,
            max_table_elements: r.read_u32("wasm_config.max_table_elements")?,
            max_section_elements: r.read_u32("wasm_config.max_section_elements")?,
            max_linear_memory_init: r.read_u32("wasm_config.max_linear_memory_init")?,
            max_func_local_bytes: r.read_u32("wasm_config.max_func_local_bytes")?,
            max_nested_structures: r.read_u32("wasm_config.max_nested_structures")?,
            max_symbol_bytes: r.read_u32("wasm_config.max_symbol_bytes")?,
            max_module_bytes: r.read_u32("wasm_config.max_module_bytes")?,
            max_code_bytes: r.read_u32("wasm_config.max_code_bytes")?,
            max_pages: r.read_u32("wasm_config.max_pages")?,
            max_call_depth: r.read_u32("wasm_config.max_call_depth")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.max_mutable_global_bytes);
        w.write_u32(self.max_table_elements);
        w.write_u32(self.max_section_elements);
        w.write_u32(self.max_linear_memory_init);
        w.write_u32(self.max_func_local_bytes);
        w.write_u32(self.max_nested_structures);
        w.write_u32(self.max_symbol_bytes);
        w.write_u32(self.max_module_bytes);
        w.write_u32(self.max_code_bytes);
        w.write_u32(self.max_pages);
        w.write_u32(self.max_call_depth);
    }
}

/// `eosio::chain::snapshot_global_property_object` (`global_property_object.hpp:132-138,210-212`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GlobalPropertyRow {
    pub proposed_schedule_block_num: Option<u32>,
    pub proposed_schedule: ProducerAuthoritySchedule,
    pub configuration: ChainConfig,
    pub chain_id: [u8; 32],
    pub wasm_configuration: WasmConfig,
}

impl GlobalPropertyRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            proposed_schedule_block_num: r
                .read_opt("global_property.proposed_schedule_block_num", |r| {
                    r.read_u32("proposed_schedule_block_num")
                })?,
            proposed_schedule: ProducerAuthoritySchedule::decode(r)?,
            configuration: ChainConfig::decode(r)?,
            chain_id: r.read_array::<32>("global_property.chain_id")?,
            wasm_configuration: WasmConfig::decode(r)?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_opt(self.proposed_schedule_block_num.as_ref(), |w, &n| {
            w.write_u32(n)
        });
        self.proposed_schedule.encode(w);
        self.configuration.encode(w);
        w.write_raw(&self.chain_id);
        self.wasm_configuration.encode(w);
    }
}

/// `protocol_state_object::activated_protocol_feature` (`protocol_state_object.hpp:27-41,86-88`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivatedProtocolFeature {
    pub feature_digest: [u8; 32],
    pub activation_block_num: u32,
}

impl ActivatedProtocolFeature {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            feature_digest: r.read_array::<32>("activated_protocol_feature.digest")?,
            activation_block_num: r.read_u32("activated_protocol_feature.activation_block_num")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_raw(&self.feature_digest);
        w.write_u32(self.activation_block_num);
    }
}

/// `eosio::chain::snapshot_protocol_state_object` (`protocol_state_object.hpp:60-65,94-96`).
///
/// Captures all 4 consensus fields (including `preactivated_protocol_features`,
/// `whitelisted_intrinsics`, and `num_supported_key_types`, which SHiP omits).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProtocolStateRow {
    pub activated_protocol_features: Vec<ActivatedProtocolFeature>,
    pub preactivated_protocol_features: Vec<[u8; 32]>,
    pub whitelisted_intrinsics: Vec<String>,
    pub num_supported_key_types: u32,
}

impl ProtocolStateRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            activated_protocol_features: r.read_vec(ActivatedProtocolFeature::decode)?,
            preactivated_protocol_features: r
                .read_vec(|r| r.read_array::<32>("preactivated_protocol_feature"))?,
            whitelisted_intrinsics: r
                .read_vec(|r| r.read_string("protocol_state.whitelisted_intrinsic"))?,
            num_supported_key_types: r.read_u32("protocol_state.num_supported_key_types")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_vec(&self.activated_protocol_features, |w, f| f.encode(w));
        w.write_vec(&self.preactivated_protocol_features, |w, d| w.write_raw(d));
        w.write_vec(&self.whitelisted_intrinsics, |w, s| w.write_string(s));
        w.write_u32(self.num_supported_key_types);
    }
}

/// `eosio::chain::dynamic_global_property_object` (`global_property_object.hpp:167-173,214-216`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DynamicGlobalPropertyRow {
    pub global_action_sequence: u64,
}

impl DynamicGlobalPropertyRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            global_action_sequence: r.read_u64("dynamic_global_property.global_action_sequence")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.global_action_sequence);
    }
}

/// `eosio::chain::block_summary_object` (`block_summary_object.hpp:16-22,37`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BlockSummaryRow {
    pub block_id: [u8; 32],
}

impl BlockSummaryRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            block_id: r.read_array::<32>("block_summary.block_id")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_raw(&self.block_id);
    }
}

/// `eosio::chain::transaction_object` (`transaction_object.hpp:20-27,49`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransactionRow {
    /// `fc::time_point_sec` (Unix seconds).
    pub expiration: u32,
    pub trx_id: [u8; 32],
}

impl TransactionRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            expiration: r.read_u32("transaction_object.expiration")?,
            trx_id: r.read_array::<32>("transaction_object.trx_id")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.expiration);
        w.write_raw(&self.trx_id);
    }
}

/// `eosio::chain::generated_transaction_object` (`generated_transaction_object.hpp:22-35,117`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedTransactionRow {
    pub trx_id: [u8; 32],
    pub sender: u64,
    pub sender_id: u128,
    pub payer: u64,
    /// `fc::time_point` (microseconds since Unix epoch).
    pub delay_until: i64,
    /// `fc::time_point` (microseconds since Unix epoch).
    pub expiration: i64,
    /// `fc::time_point` (microseconds since Unix epoch).
    pub published: i64,
    pub packed_trx: Vec<u8>,
}

impl GeneratedTransactionRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            trx_id: r.read_array::<32>("generated_transaction.trx_id")?,
            sender: r.read_u64("generated_transaction.sender")?,
            sender_id: r.read_u128("generated_transaction.sender_id")?,
            payer: r.read_u64("generated_transaction.payer")?,
            delay_until: r.read_i64("generated_transaction.delay_until")?,
            expiration: r.read_i64("generated_transaction.expiration")?,
            published: r.read_i64("generated_transaction.published")?,
            packed_trx: r.read_bytes("generated_transaction.packed_trx")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_raw(&self.trx_id);
        w.write_u64(self.sender);
        w.write_u128(self.sender_id);
        w.write_u64(self.payer);
        w.write_i64(self.delay_until);
        w.write_i64(self.expiration);
        w.write_i64(self.published);
        w.write_bytes(&self.packed_trx);
    }
}

/// `eosio::chain::table_id_object` (`contract_table_objects.hpp:17-26,335`).
///
/// Preserves both `payer` and `count` (unlike `snapshot-load`, which drops both,
/// and unlike SHiP, which omits `count`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableIdRow {
    pub code: u64,
    pub scope: u64,
    pub table: u64,
    pub payer: u64,
    pub count: u32,
}

impl TableIdRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            code: r.read_u64("table_id.code")?,
            scope: r.read_u64("table_id.scope")?,
            table: r.read_u64("table_id.table")?,
            payer: r.read_u64("table_id.payer")?,
            count: r.read_u32("table_id.count")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.code);
        w.write_u64(self.scope);
        w.write_u64(self.table);
        w.write_u64(self.payer);
        w.write_u32(self.count);
    }
}

/// `eosio::chain::code_object` (`code_object.hpp:9-19,40`).
///
/// Directly powers Spike 1 (`bytecode-census`) by exposing raw WASM `code` bytes,
/// `code_hash`, `code_ref_count`, `first_block_used`, `vm_type`, and `vm_version`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeRow {
    pub code_hash: [u8; 32],
    pub code: Vec<u8>,
    pub code_ref_count: u64,
    pub first_block_used: u32,
    pub vm_type: u8,
    pub vm_version: u8,
}

impl CodeRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            code_hash: r.read_array::<32>("code_object.code_hash")?,
            code: r.read_bytes("code_object.code")?,
            code_ref_count: r.read_u64("code_object.code_ref_count")?,
            first_block_used: r.read_u32("code_object.first_block_used")?,
            vm_type: r.read_u8("code_object.vm_type")?,
            vm_version: r.read_u8("code_object.vm_version")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_raw(&self.code_hash);
        w.write_bytes(&self.code);
        w.write_u64(self.code_ref_count);
        w.write_u32(self.first_block_used);
        w.write_u8(self.vm_type);
        w.write_u8(self.vm_version);
    }
}

/// `eosio::chain::key_value_object` (`contract_table_objects.hpp:336`, v8 chunked by flattened `table_id`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyValueRow {
    pub table_id: i64,
    pub primary_key: u64,
    pub payer: u64,
    pub value: Vec<u8>,
}

/// `eosio::chain::index64_object` (`contract_table_objects.hpp:339-341`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index64Row {
    pub table_id: i64,
    pub primary_key: u64,
    pub payer: u64,
    pub secondary_key: u64,
}

/// `eosio::chain::index128_object` (`contract_table_objects.hpp:339-342`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index128Row {
    pub table_id: i64,
    pub primary_key: u64,
    pub payer: u64,
    pub secondary_key: u128,
}

/// `eosio::chain::index256_object` (`contract_table_objects.hpp:339-343`).
///
/// Stored as raw chainbase little-endian `[u128; 2]` (unlike SHiP, which reverses
/// each 16-byte half in `serialization.hpp:263-271`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index256Row {
    pub table_id: i64,
    pub primary_key: u64,
    pub payer: u64,
    pub secondary_key: [u128; 2],
}

impl Index256Row {
    /// Returns the SHiP-encoded 32-byte key (each 16-byte half reversed).
    #[must_use]
    pub fn to_ship_bytes(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        out[..16].copy_from_slice(&self.secondary_key[0].to_le_bytes());
        out[16..].copy_from_slice(&self.secondary_key[1].to_le_bytes());
        out[..16].reverse();
        out[16..].reverse();
        out
    }
}

/// `eosio::chain::index_double_object` (preserves exact raw IEEE-754 bits, incl. `-0.0` vs `+0.0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexDoubleRow {
    pub table_id: i64,
    pub primary_key: u64,
    pub payer: u64,
    pub secondary_key_bits: u64,
}

/// `eosio::chain::index_long_double_object` (preserves exact raw 16-byte IEEE-754 quad bits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexLongDoubleRow {
    pub table_id: i64,
    pub primary_key: u64,
    pub payer: u64,
    pub secondary_key_bits: [u8; 16],
}

/// `eosio::chain::permission_level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionLevel {
    pub actor: u64,
    pub permission: u64,
}

/// `eosio::chain::permission_level_weight`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionLevelWeight {
    pub permission: PermissionLevel,
    pub weight: u16,
}

/// `eosio::chain::wait_weight`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitWeight {
    pub wait_sec: u32,
    pub weight: u16,
}

/// `eosio::chain::authority`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Authority {
    pub threshold: u32,
    pub keys: Vec<KeyWeight>,
    pub accounts: Vec<PermissionLevelWeight>,
    pub waits: Vec<WaitWeight>,
}

impl Authority {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        let threshold = r.read_u32("authority.threshold")?;
        let keys = r.read_vec(KeyWeight::decode)?;
        let accounts = r.read_vec(|r| {
            Ok(PermissionLevelWeight {
                permission: PermissionLevel {
                    actor: r.read_u64("permission_level.actor")?,
                    permission: r.read_u64("permission_level.permission")?,
                },
                weight: r.read_u16("permission_level_weight.weight")?,
            })
        })?;
        let waits = r.read_vec(|r| {
            Ok(WaitWeight {
                wait_sec: r.read_u32("wait_weight.wait_sec")?,
                weight: r.read_u16("wait_weight.weight")?,
            })
        })?;
        Ok(Self {
            threshold,
            keys,
            accounts,
            waits,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.threshold);
        w.write_vec(&self.keys, |w, k| k.encode(w));
        w.write_vec(&self.accounts, |w, a| {
            w.write_u64(a.permission.actor);
            w.write_u64(a.permission.permission);
            w.write_u16(a.weight);
        });
        w.write_vec(&self.waits, |w, ww| {
            w.write_u32(ww.wait_sec);
            w.write_u16(ww.weight);
        });
    }
}

/// `eosio::chain::permission_usage_object` view (`permission_object.hpp:9-14,126`).
///
/// In Spring v8 snapshots, `permission_usage_object` is inlined into
/// `snapshot_permission_object::last_used` (`authorization_manager.cpp:52-54,83-88`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionUsageRow {
    pub last_used: i64,
}

/// `eosio::chain::snapshot_permission_object` (`permission_object.hpp:73-80,124`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRow {
    pub parent: u64,
    pub owner: u64,
    pub name: u64,
    pub last_updated: i64,
    /// Inlined from `permission_usage_object::last_used` (omitted by SHiP).
    pub last_used: i64,
    pub auth: Authority,
}

impl PermissionRow {
    /// Returns the inlined [`PermissionUsageRow`] associated with this permission.
    #[must_use]
    pub const fn usage(&self) -> PermissionUsageRow {
        PermissionUsageRow {
            last_used: self.last_used,
        }
    }

    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            parent: r.read_u64("permission.parent")?,
            owner: r.read_u64("permission.owner")?,
            name: r.read_u64("permission.name")?,
            last_updated: r.read_i64("permission.last_updated")?,
            last_used: r.read_i64("permission.last_used")?,
            auth: Authority::decode(r)?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.parent);
        w.write_u64(self.owner);
        w.write_u64(self.name);
        w.write_i64(self.last_updated);
        w.write_i64(self.last_used);
        self.auth.encode(w);
    }
}

/// `eosio::chain::permission_link_object` (`permission_link_object.hpp:13-22,78`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionLinkRow {
    pub account: u64,
    pub code: u64,
    pub message_type: u64,
    pub required_permission: u64,
}

impl PermissionLinkRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            account: r.read_u64("permission_link.account")?,
            code: r.read_u64("permission_link.code")?,
            message_type: r.read_u64("permission_link.message_type")?,
            required_permission: r.read_u64("permission_link.required_permission")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.account);
        w.write_u64(self.code);
        w.write_u64(self.message_type);
        w.write_u64(self.required_permission);
    }
}

/// `eosio::chain::resource_limits::usage_accumulator` (`resource_limits_private.hpp:81-83,334`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UsageAccumulator {
    pub last_ordinal: u32,
    pub value_ex: u64,
    pub consumed: u64,
}

impl UsageAccumulator {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            last_ordinal: r.read_u32("usage_accumulator.last_ordinal")?,
            value_ex: r.read_u64("usage_accumulator.value_ex")?,
            consumed: r.read_u64("usage_accumulator.consumed")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u32(self.last_ordinal);
        w.write_u64(self.value_ex);
        w.write_u64(self.consumed);
    }
}

/// `eosio::chain::resource_limits::ratio` (`resource_limits.hpp:18-33`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Ratio {
    pub numerator: u64,
    pub denominator: u64,
}

impl Ratio {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            numerator: r.read_u64("ratio.numerator")?,
            denominator: r.read_u64("ratio.denominator")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.numerator);
        w.write_u64(self.denominator);
    }
}

/// `eosio::chain::resource_limits::elastic_limit_parameters` (`resource_limits.hpp:35-43`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ElasticLimitParameters {
    pub target: u64,
    pub max: u64,
    pub periods: u32,
    pub max_multiplier: u32,
    pub contract_rate: Ratio,
    pub expand_rate: Ratio,
}

impl ElasticLimitParameters {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            target: r.read_u64("elastic_limit_parameters.target")?,
            max: r.read_u64("elastic_limit_parameters.max")?,
            periods: r.read_u32("elastic_limit_parameters.periods")?,
            max_multiplier: r.read_u32("elastic_limit_parameters.max_multiplier")?,
            contract_rate: Ratio::decode(r)?,
            expand_rate: Ratio::decode(r)?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.target);
        w.write_u64(self.max);
        w.write_u32(self.periods);
        w.write_u32(self.max_multiplier);
        self.contract_rate.encode(w);
        self.expand_rate.encode(w);
    }
}

/// `eosio::chain::resource_limits::resource_limits_object` (`resource_limits_private.hpp:337`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceLimitsRow {
    pub owner: u64,
    pub net_weight: i64,
    pub cpu_weight: i64,
    pub ram_bytes: i64,
}

impl ResourceLimitsRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            owner: r.read_u64("resource_limits.owner")?,
            net_weight: r.read_i64("resource_limits.net_weight")?,
            cpu_weight: r.read_i64("resource_limits.cpu_weight")?,
            ram_bytes: r.read_i64("resource_limits.ram_bytes")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.owner);
        w.write_i64(self.net_weight);
        w.write_i64(self.cpu_weight);
        w.write_i64(self.ram_bytes);
    }
}

/// `eosio::chain::resource_limits::resource_usage_object` (`resource_limits_private.hpp:338`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceUsageRow {
    pub owner: u64,
    pub net_usage: UsageAccumulator,
    pub cpu_usage: UsageAccumulator,
    pub ram_usage: u64,
}

impl ResourceUsageRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            owner: r.read_u64("resource_usage.owner")?,
            net_usage: UsageAccumulator::decode(r)?,
            cpu_usage: UsageAccumulator::decode(r)?,
            ram_usage: r.read_u64("resource_usage.ram_usage")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        w.write_u64(self.owner);
        self.net_usage.encode(w);
        self.cpu_usage.encode(w);
        w.write_u64(self.ram_usage);
    }
}

/// `eosio::chain::resource_limits::resource_limits_state_object` (`resource_limits_private.hpp:340`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ResourceLimitsStateRow {
    pub average_block_net_usage: UsageAccumulator,
    pub average_block_cpu_usage: UsageAccumulator,
    pub pending_net_usage: u64,
    pub pending_cpu_usage: u64,
    pub total_net_weight: u64,
    pub total_cpu_weight: u64,
    pub total_ram_bytes: u64,
    pub virtual_net_limit: u64,
    pub virtual_cpu_limit: u64,
}

impl ResourceLimitsStateRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            average_block_net_usage: UsageAccumulator::decode(r)?,
            average_block_cpu_usage: UsageAccumulator::decode(r)?,
            pending_net_usage: r.read_u64("resource_limits_state.pending_net_usage")?,
            pending_cpu_usage: r.read_u64("resource_limits_state.pending_cpu_usage")?,
            total_net_weight: r.read_u64("resource_limits_state.total_net_weight")?,
            total_cpu_weight: r.read_u64("resource_limits_state.total_cpu_weight")?,
            total_ram_bytes: r.read_u64("resource_limits_state.total_ram_bytes")?,
            virtual_net_limit: r.read_u64("resource_limits_state.virtual_net_limit")?,
            virtual_cpu_limit: r.read_u64("resource_limits_state.virtual_cpu_limit")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        self.average_block_net_usage.encode(w);
        self.average_block_cpu_usage.encode(w);
        w.write_u64(self.pending_net_usage);
        w.write_u64(self.pending_cpu_usage);
        w.write_u64(self.total_net_weight);
        w.write_u64(self.total_cpu_weight);
        w.write_u64(self.total_ram_bytes);
        w.write_u64(self.virtual_net_limit);
        w.write_u64(self.virtual_cpu_limit);
    }
}

/// `eosio::chain::resource_limits::resource_limits_config_object` (`resource_limits_private.hpp:339`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ResourceLimitsConfigRow {
    pub cpu_limit_parameters: ElasticLimitParameters,
    pub net_limit_parameters: ElasticLimitParameters,
    pub account_cpu_usage_average_window: u32,
    pub account_net_usage_average_window: u32,
}

impl ResourceLimitsConfigRow {
    pub fn decode(r: &mut BinReader<'_>) -> Result<Self, SnapshotError> {
        Ok(Self {
            cpu_limit_parameters: ElasticLimitParameters::decode(r)?,
            net_limit_parameters: ElasticLimitParameters::decode(r)?,
            account_cpu_usage_average_window: r
                .read_u32("resource_limits_config.account_cpu_usage_average_window")?,
            account_net_usage_average_window: r
                .read_u32("resource_limits_config.account_net_usage_average_window")?,
        })
    }

    pub fn encode(&self, w: &mut BinWriter) {
        self.cpu_limit_parameters.encode(w);
        self.net_limit_parameters.encode(w);
        w.write_u32(self.account_cpu_usage_average_window);
        w.write_u32(self.account_net_usage_average_window);
    }
}

/// Decoded contents of any of the **25** Spring v8 portable snapshot sections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectionData {
    ChainSnapshotHeader(ChainSnapshotHeader),
    BlockState(Box<BlockStateDataV8>),
    Account(Vec<AccountRow>),
    AccountMetadata(Vec<AccountMetadataRow>),
    AccountRamCorrection(Vec<AccountRamCorrectionRow>),
    GlobalProperty(GlobalPropertyRow),
    ProtocolState(ProtocolStateRow),
    DynamicGlobalProperty(DynamicGlobalPropertyRow),
    BlockSummary(Vec<BlockSummaryRow>),
    Transaction(Vec<TransactionRow>),
    GeneratedTransaction(Vec<GeneratedTransactionRow>),
    TableId(Vec<TableIdRow>),
    Code(Vec<CodeRow>),
    KeyValue(Vec<KeyValueRow>),
    Index64(Vec<Index64Row>),
    Index128(Vec<Index128Row>),
    Index256(Vec<Index256Row>),
    IndexDouble(Vec<IndexDoubleRow>),
    IndexLongDouble(Vec<IndexLongDoubleRow>),
    Permission(Vec<PermissionRow>),
    PermissionLink(Vec<PermissionLinkRow>),
    ResourceLimits(Vec<ResourceLimitsRow>),
    ResourceUsage(Vec<ResourceUsageRow>),
    ResourceLimitsState(ResourceLimitsStateRow),
    ResourceLimitsConfig(ResourceLimitsConfigRow),
    /// Unknown forward-compatible section preserved as raw bytes.
    Unknown {
        name: String,
        rows: u64,
        raw: Vec<u8>,
    },
}

/// Decodes a chunked v7+ contract database section (`controller.cpp:2252-2271`):
/// repeated `(table_id: i64, rows_for_this_tid: varuint32, row[0..rows_for_this_tid])`.
pub(crate) fn decode_chunked_contract_rows<T>(
    r: &mut BinReader<'_>,
    mut decode_row: impl FnMut(&mut BinReader<'_>, i64) -> Result<T, SnapshotError>,
) -> Result<Vec<T>, SnapshotError> {
    let mut out = Vec::new();
    while !r.is_empty() {
        let table_id = r.read_i64("contract_section.table_id")?;
        let count = r.read_varuint32()? as usize;
        for _ in 0..count {
            out.push(decode_row(r, table_id)?);
        }
    }
    Ok(out)
}

/// Encodes rows grouped by consecutive `table_id` chunks matching Spring v8
/// `add_contract_rows_to_snapshot()` (`controller.cpp:2185-2218`), returning
/// `(section_row_count, payload_bytes)` where `section_row_count` counts the
/// `table_id` + `size` header rows + data rows exactly as Spring writes them.
pub(crate) fn encode_chunked_contract_rows<T>(
    rows: &[T],
    table_id_of: impl Fn(&T) -> i64,
    mut encode_row: impl FnMut(&mut BinWriter, &T),
) -> (u64, Vec<u8>) {
    let mut w = BinWriter::new();
    let mut section_rows = 0u64;
    let mut i = 0usize;
    while i < rows.len() {
        let tid = table_id_of(&rows[i]);
        let start = i;
        while i < rows.len() && table_id_of(&rows[i]) == tid {
            i += 1;
        }
        let group = &rows[start..i];
        w.write_i64(tid);
        w.write_varuint32(u32::try_from(group.len()).expect("group fits u32"));
        for row in group {
            encode_row(&mut w, row);
        }
        section_rows += 2 + group.len() as u64;
    }
    (section_rows, w.into_bytes())
}
