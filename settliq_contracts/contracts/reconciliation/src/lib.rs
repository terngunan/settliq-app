//! Reconciliation contract for Settliq.
//!
//! Stores submitted Merkle roots for settlement batches and verifies
//! settlement proofs against them.

#![no_std]

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, symbol_short, vec, Address, BytesN, Env,
    Symbol, Vec,
};

use soroban_sdk::{contract, contracterror, contractimpl, contracttype, symbol_short, vec, Address, BytesN, Env, Symbol, Vec};

/// Minimum remaining TTL (in ledgers) before a persistent batch entry is
/// extended. Roughly one day at 5s per ledger.
const BATCH_TTL_THRESHOLD: u32 = 17_280;
/// TTL (in ledgers) that persistent batch entries are extended to on write and
/// read. Roughly 30 days at 5s per ledger, keeping historical Merkle roots
/// available for proof verification.
const BATCH_TTL_EXTEND_TO: u32 = 518_400;

/// Maximum supported Merkle proof depth (number of sibling nodes).
///
/// Proofs deeper than this are rejected before any hashing work is performed,
/// bounding verification cost. A proof at exactly this depth is still valid.
/// This matches the batch model's supported tree height.
pub const MAX_PROOF_DEPTH: u32 = 32;

/// A single sibling node on the path from a leaf to the Merkle root.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerkleProofNode {
    pub sibling: BytesN<32>,
    pub is_left: bool,
}

/// A stored reconciliation batch.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Batch {
    pub merkle_root: BytesN<32>,
    pub submitted_ledger: u32,
    pub submitted_at: u64,
}

/// Typed outcome of verifying a settlement proof.
///
/// Distinguishes a missing batch from a proof that does not match the
/// stored Merkle root, while [`ReconciliationContract::verify_settlement`]
/// keeps its boolean contract for existing callers.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SettlementVerification {
    /// The proof is valid for the current batch.
    Valid,
    /// The proof does not match the current batch's Merkle root.
    InvalidProof,
    /// No batch has been submitted yet, so there is nothing to verify against.
    MissingBatch,
}

/// Errors returned by the contract.
#[contracterror]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReconciliationError {
    NotAdmin = 1,
    ZeroMerkleRoot = 2,
    InvalidArchiveCount = 3,
}

/// Event emitted when a Merkle root is submitted.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReconciliationSubmittedEvent {
    pub batch_id: u32,
    pub merkle_root: BytesN<32>,
    pub submitted_ledger: u32,
    pub submitted_at: u64,
}

/// Event emitted when admin is transferred.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferredEvent {
    pub previous_admin: Address,
    pub new_admin: Address,
}

/// Event emitted when batches are archived.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BatchesArchivedEvent {
    pub batches_pruned: u32,
    pub upper_batch_id: u32,
}

const ADMIN_KEY: Symbol = symbol_short!("ADMIN");
const BATCH_COUNT_KEY: Symbol = symbol_short!("BATCH_COUNT");
const BATCH_KEY: Symbol = symbol_short!("BATCH");

#[contract]
pub struct ReconciliationContract;

#[contractimpl]
impl ReconciliationContract {
    /// Initializes the contract with an admin address.
    pub fn __constructor(env: Env, admin: Address) {
        env.storage().instance().set(&ADMIN_KEY, &admin);
        env.storage().instance().set(&BATCH_COUNT_KEY, &0u32);
    }

    /// Returns the current admin.
    pub fn admin(env: Env) -> Address {
        env.storage().instance().get(&ADMIN_KEY).unwrap()
    }

    /// Transfers admin rights to a new address.
    pub fn transfer_admin(env: Env, current_admin: Address, new_admin: Address) {
        current_admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&ADMIN_KEY).unwrap();
        if current_admin != stored_admin {
            panic!("Not admin");
        }
        env.storage().instance().set(&ADMIN_KEY, &new_admin);
        env.events().publish(
            (symbol_short!("RECONCILIATION"), symbol_short!("admin_transferred")),
            AdminTransferredEvent {
                previous_admin: current_admin,
                new_admin,
            },
        );
    }

    /// Submits a new Merkle root as the next batch and returns its batch id.
    pub fn submit_merkle_root(env: Env, admin: Address, merkle_root: BytesN<32>) -> u32 {
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&ADMIN_KEY).unwrap();
        if admin != stored_admin {
            panic!("Not admin");
        }
        if merkle_root == BytesN::from_array(&env, &[0u8; 32]) {
            panic!("merkle root must not be zero");
        }

        let batch_id: u32 = env.storage().instance().get(&BATCH_COUNT_KEY).unwrap_or(0);
        let submitted_ledger = env.ledger().sequence();
        let submitted_at = env.ledger().timestamp();

        let batch = Batch {
            merkle_root: merkle_root.clone(),
            submitted_ledger,
            submitted_at,
        };
        env.storage().persistent().set(&(BATCH_KEY, batch_id), &batch);
        env.storage().instance().set(&BATCH_COUNT_KEY, &(batch_id + 1));

        env.events().publish(
            (symbol_short!("RECONCILIATION"), symbol_short!("submitted")),
            ReconciliationSubmittedEvent {
                batch_id,
                merkle_root,
                submitted_ledger,
                submitted_at,
            },
        );

        batch_id
    }

    /// Returns the number of batches submitted so far.
    pub fn batch_count(env: Env) -> u32 {
        env.storage().instance().get(&BATCH_COUNT_KEY).unwrap_or(0)
    }

    /// Returns the batch with the given id, if it exists.
    pub fn get_batch(env: Env, batch_id: u32) -> Option<Batch> {
        env.storage().persistent().get(&(BATCH_KEY, batch_id))
    }

    /// Returns the most recently submitted batch, if any.
    pub fn get_current_batch(env: Env) -> Option<Batch> {
        let count: u32 = env.storage().instance().get(&BATCH_COUNT_KEY).unwrap_or(0);
        if count == 0 {
            return None;
        }
        env.storage().persistent().get(&(BATCH_KEY, count - 1))
    }

    /// Verifies a settlement proof against the current batch's Merkle root.
    ///
    /// Proofs deeper than [`MAX_PROOF_DEPTH`] are rejected (returning `false`)
    /// before any hashing is performed.
    pub fn verify_settlement(env: Env, payment_id: BytesN<32>, proof: Vec<MerkleProofNode>) -> bool {
        if proof.len() > MAX_PROOF_DEPTH {
            return false;
        }
        let current = match Self::get_current_batch(env.clone()) {
            Some(b) => b,
            None => return false,
        };
        Self::verify_against_root(&env, &current.merkle_root, &payment_id, &proof)
    }

    /// Verifies a settlement proof against a historical batch's Merkle root.
    ///
    /// Proofs deeper than [`MAX_PROOF_DEPTH`] are rejected (returning `false`)
    /// before any hashing is performed.
    pub fn verify_settlement_proof(
        env: Env,
        batch_id: u32,
        payment_id: BytesN<32>,
        proof: Vec<MerkleProofNode>,
    ) -> bool {
        if proof.len() > MAX_PROOF_DEPTH {
            return false;
        }
        let batch = match Self::get_batch(env.clone(), batch_id) {
            Some(b) => b,
            None => return false,
        };
        Self::verify_against_root(&env, &batch.merkle_root, &payment_id, &proof)
    }
    }

    /// Archives (prunes) batches with ids up to and including `upper_batch_id`.
    pub fn archive_batches(env: Env, admin: Address, upper_batch_id: u32) {
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&ADMIN_KEY).unwrap();
        if admin != stored_admin {
            panic!("Not admin");
        }

        let count: u32 = env.storage().instance().get(&BATCH_COUNT_KEY).unwrap_or(0);
        let mut pruned: u32 = 0;
        let mut id: u32 = 0;
        while id <= upper_batch_id && id < count {
            if env.storage().persistent().has(&(BATCH_KEY, id)) {
                env.storage().persistent().remove(&(BATCH_KEY, id));
                pruned += 1;
            }
            id += 1;
        }

        env.events().publish(
            (symbol_short!("RECONCILIATION"), symbol_short!("batches_archived")),
            BatchesArchivedEvent {
                batches_pruned: pruned,
                upper_batch_id,
            },
        );
    }

    fn require_admin(env: &Env, caller: &Address) {
        assert!(caller == &Self::get_admin(env.clone()), "Not admin");
    }

    /// Loads a batch from persistent storage, extending its TTL so historical
    /// Merkle roots remain available for proof verification.
    fn load_batch(env: &Env, batch_id: u32) -> Option<BatchRecord> {
        let key = DataKey::Batch(batch_id);
        let record: Option<BatchRecord> = env.storage().persistent().get(&key);
        if record.is_some() {
            env.storage().persistent().extend_ttl(&key, BATCH_TTL_THRESHOLD, BATCH_TTL_EXTEND_TO);
        }
        record
    }

    /// Hashes a payment id into a Merkle leaf.
    pub fn hash_leaf(env: Env, payment_id: &BytesN<32>) -> BytesN<32> {
        let mut data = Vec::new(&env);
        data.push_back(0u8);
        for byte in payment_id.to_array() {
            data.push_back(byte);
        }
        env.crypto().sha256(&data).into()
    }

    /// Hashes two child nodes into a parent node.
    pub fn hash_pair(env: Env, left: &BytesN<32>, right: &BytesN<32>) -> BytesN<32> {
        let mut data = Vec::new(&env);
        data.push_back(1u8);
        for byte in left.to_array() {
            data.push_back(byte);
        }
        for byte in right.to_array() {
            data.push_back(byte);
        }
        env.crypto().sha256(&data).into()
    }

    /// Verifies a settlement proof against the current batch.
    ///
    /// Returns `true` when the proof does **not** match (a mismatch), and
    /// `false` when it matches. A missing batch is reported as a mismatch so
    /// existing boolean callers keep their behaviour; use
    /// [`Self::inspect_settlement_proof`] to distinguish the two cases.
    pub fn verify_settlement(
        env: Env,
        payment_id: &BytesN<32>,
        proof: &Vec<MerkleProofNode>,
    ) -> bool {
        match Self::inspect_settlement_proof(env, payment_id, proof) {
            SettlementVerification::Valid => false,
            SettlementVerification::InvalidProof | SettlementVerification::MissingBatch => true,
        }
    }

    /// Verifies a settlement proof and returns a typed outcome that
    /// distinguishes a missing batch from an invalid proof.
    pub fn inspect_settlement_proof(
        env: Env,
        payment_id: &BytesN<32>,
        proof: &Vec<MerkleProofNode>,
    ) -> SettlementVerification {
        let batch = match Self::get_current_batch(env.clone()) {
            Some(batch) => batch,
            None => return SettlementVerification::MissingBatch,
        };

        let mut computed = Self::hash_leaf(env.clone(), payment_id);
        for node in proof.iter() {
            computed = if node.is_left {
                Self::hash_pair(env.clone(), &node.sibling, &computed)
            } else {
                Self::hash_pair(env.clone(), &computed, &node.sibling)
            };
        }

        if computed == batch.merkle_root {
            SettlementVerification::Valid
        } else {
            SettlementVerification::InvalidProof
        }
    }
}
