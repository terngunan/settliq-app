#![cfg(test)]

use crate::{
    AdminTransferredEvent, BatchesArchivedEvent, MerkleProofNode, ReconciliationContract,
    ReconciliationContractClient, ReconciliationSubmittedEvent, SettlementVerification, MAX_PROOF_DEPTH,
};
use soroban_sdk::{
    testutils::{Address as _, Events, Ledger},
    vec, Address, BytesN, Env, IntoVal, TryFromVal,
};

fn setup_env() -> (Env, ReconciliationContractClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(ReconciliationContract, (&admin,));
    let client = ReconciliationContractClient::new(&env, &contract_id);

    (env, client, admin)
}

fn make_id(env: &Env, seed: u8) -> BytesN<32> {
    BytesN::from_array(env, &[seed; 32])
}

fn hash_leaf(env: &Env, payment_id: &BytesN<32>) -> BytesN<32> { ReconciliationContract::hash_leaf(env, payment_id) }
fn hash_pair(env: &Env, left: &BytesN<32>, right: &BytesN<32>) -> BytesN<32> { ReconciliationContract::hash_pair(env, left, right) }

#[test]
fn test_admin_can_submit_merkle_root_and_store_batch() {
    let (env, client, admin) = setup_env();
    env.ledger().set_sequence_number(50);
    env.ledger().set_timestamp(1_710_000_000);

    let payment_a = make_id(&env, 1);
    let payment_b = make_id(&env, 2);
    let root = hash_pair(&env, &hash_leaf(&env, &payment_a), &hash_leaf(&env, &payment_b));

    client.submit_merkle_root(&admin, &root);
    let batch = client.get_current_batch().unwrap();

    assert_eq!(batch.merkle_root, root);
    assert_eq!(batch.submitted_ledger, 50);
    assert_eq!(batch.submitted_at, 1_710_000_000);
}

#[test]
#[should_panic(expected = "merkle root must not be zero")]
fn test_submit_zero_merkle_root_panics() {
    let (env, client, admin) = setup_env();
    let zero_root = BytesN::from_array(&env, &[0u8; 32]);
    client.submit_merkle_root(&admin, &zero_root);
}

#[test]
fn test_verify_settlement_valid_proof_returns_no_mismatch() {
    let (env, client, admin) = setup_env();
    let payment_a = make_id(&env, 10);
    let payment_b = make_id(&env, 20);

    let leaf_a = hash_leaf(&env, &payment_a);
    let leaf_b = hash_leaf(&env, &payment_b);
    let root = hash_pair(&env, &leaf_a, &leaf_b);
    client.submit_merkle_root(&admin, &root);

    let proof = vec![
        &env,
        MerkleProofNode {
            sibling: leaf_b,
            is_left: false,
        },
    ];

    let mismatch = client.verify_settlement(&payment_a, &proof);
    assert!(!mismatch);
}

#[test]
fn test_verify_settlement_invalid_proof_returns_mismatch() {
    let (env, client, admin) = setup_env();
    let payment_a = make_id(&env, 11);
    let payment_b = make_id(&env, 22);
    let wrong = make_id(&env, 99);

    let leaf_a = hash_leaf(&env, &payment_a);
    let leaf_b = hash_leaf(&env, &payment_b);
    let wrong_leaf = hash_leaf(&env, &wrong);
    let root = hash_pair(&env, &leaf_a, &leaf_b);
    client.submit_merkle_root(&admin, &root);

    let invalid_proof = vec![
        &env,
        MerkleProofNode {
            sibling: wrong_leaf,
            is_left: false,
        },
    ];

    let mismatch = client.verify_settlement(&payment_a, &invalid_proof);
    assert!(mismatch);
}

#[test]
fn test_inspect_settlement_proof_distinguishes_missing_batch() {
    let (env, client, _admin) = setup_env();
    let payment_a = make_id(&env, 10);
    let payment_b = make_id(&env, 20);
    let leaf_b = hash_leaf(&env, &payment_b);

    let proof = vec![
        &env,
        MerkleProofNode {
            sibling: leaf_b,
            is_left: false,
        },
    ];

    // No batch has been submitted yet.
    assert_eq!(
        client.inspect_settlement_proof(&payment_a, &proof),
        SettlementVerification::MissingBatch
    );
    // Existing boolean callers still see a mismatch.
    assert!(client.verify_settlement(&payment_a, &proof));
}

#[test]
fn test_inspect_settlement_proof_distinguishes_valid_and_invalid() {
    let (env, client, admin) = setup_env();
    let payment_a = make_id(&env, 10);
    let payment_b = make_id(&env, 20);
    let wrong = make_id(&env, 99);

    let leaf_a = hash_leaf(&env, &payment_a);
    let leaf_b = hash_leaf(&env, &payment_b);
    let wrong_leaf = hash_leaf(&env, &wrong);
    let root = hash_pair(&env, &leaf_a, &leaf_b);
    client.submit_merkle_root(&admin, &root);

    let valid_proof = vec![
        &env,
        MerkleProofNode {
            sibling: leaf_b,
            is_left: false,
        },
    ];
    let invalid_proof = vec![
        &env,
        MerkleProofNode {
            sibling: wrong_leaf,
            is_left: false,
        },
    ];

    assert_eq!(
        client.inspect_settlement_proof(&payment_a, &valid_proof),
        SettlementVerification::Valid
    );
    assert_eq!(
        client.inspect_settlement_proof(&payment_a, &invalid_proof),
        SettlementVerification::InvalidProof
    );
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_non_admin_cannot_submit_merkle_root() {
    let (env, client, _admin) = setup_env();
    let random = Address::generate(&env);
    let root = make_id(&env, 42);
    client.submit_merkle_root(&random, &root);
}

#[test]
fn test_admin_can_transfer_admin() {
    let (env, client, admin) = setup_env();
    let new_admin = Address::generate(&env);
    client.transfer_admin(&admin, &new_admin);
    client.submit_merkle_root(&new_admin, &make_id(&env, 9));
}

#[test]
fn test_submit_emits_reconciliation_submitted_event() {
    let (env, client, admin) = setup_env();
    env.ledger().set_sequence_number(77);
    env.ledger().set_timestamp(1_720_000_000);

    let root = make_id(&env, 7);
    client.submit_merkle_root(&admin, &root);

    let all_events = env.events().all();
    let event = all_events.last().unwrap();

    let expected_topic = ("RECONCILIATION", "submitted").into_val(&env);
    assert_eq!(event.1, expected_topic);

    let payload = ReconciliationSubmittedEvent::try_from_val(&env, &event.2).unwrap();
    assert_eq!(payload.merkle_root, root);
    assert_eq!(payload.submitted_ledger, 77);
    assert_eq!(payload.submitted_at, 1_720_000_000);
    // The ID is what an indexer needs to ask for this root again later.
    assert_eq!(payload.batch_id, 0);
}

#[test]
fn test_transfer_admin_emits_admin_transferred_event() {
    let (env, client, admin) = setup_env();
    let new_admin = Address::generate(&env);

    client.transfer_admin(&admin, &new_admin);

    let all_events = env.events().all();
    let event = all_events.last().unwrap();

    let expected_topic = ("RECONCILIATION", "admin_transferred").into_val(&env);
    assert_eq!(event.1, expected_topic);

    let payload = AdminTransferredEvent::try_from_val(&env, &event.2).unwrap();
    assert_eq!(payload.previous_admin, admin);
    assert_eq!(payload.new_admin, new_admin);
}

#[test]
fn test_archive_batches_emits_batches_archived_event() {
    let (env, client, admin) = setup_env();

    client.submit_merkle_root(&admin, &make_id(&env, 1));
    client.submit_merkle_root(&admin, &make_id(&env, 2));
    client.submit_merkle_root(&admin, &make_id(&env, 3));

    client.archive_batches(&admin, &1);

    let all_events = env.events().all();
    let event = all_events.last().unwrap();

    let expected_topic = ("RECONCILIATION", "batches_archived").into_val(&env);
    assert_eq!(event.1, expected_topic);

    let payload = BatchesArchivedEvent::try_from_val(&env, &event.2).unwrap();
    assert_eq!(payload.batches_pruned, 2);
    assert_eq!(payload.upper_batch_id, 1);

    // Pruned batches are gone; the surviving one is still readable.
    assert!(client.get_batch(&0).is_none());
    assert!(client.get_batch(&1).is_none());
    assert!(client.get_batch(&2).is_some());
}

// ---------------------------------------------------------------------------
// Historical batches (#1027)
// ---------------------------------------------------------------------------

/// Builds a two-leaf tree and returns `(root, proof_for_a)`.
fn two_leaf_tree(
    env: &Env,
    a: &BytesN<32>,
    b: &BytesN<32>,
) -> (BytesN<32>, soroban_sdk::Vec<MerkleProofNode>) {
    let leaf_a = hash_leaf(env, a);
    let leaf_b = hash_leaf(env, b);
    let root = hash_pair(env, &leaf_a, &leaf_b);
    let proof = vec![
        env,
        MerkleProofNode {
            sibling: leaf_b,
            is_left: false,
        },
    ];
    (root, proof)
}

#[test]
fn test_submit_returns_incrementing_batch_ids() {
    let (env, client, admin) = setup_env();

    assert_eq!(client.batch_count(), 0);
    assert_eq!(client.submit_merkle_root(&admin, &make_id(&env, 1)), 0);
    assert_eq!(client.submit_merkle_root(&admin, &make_id(&env, 2)), 1);
    assert_eq!(client.submit_merkle_root(&admin, &make_id(&env, 3)), 2);
    assert_eq!(client.batch_count(), 3);
}

#[test]
fn test_every_submitted_batch_is_retained() {
    let (env, client, admin) = setup_env();

    let first = make_id(&env, 1);
    let second = make_id(&env, 2);
    client.submit_merkle_root(&admin, &first);
    client.submit_merkle_root(&admin, &second);

    // Before this fix the first root was gone the moment the second landed.
    assert_eq!(client.get_batch(&0).unwrap().merkle_root, first);
    assert_eq!(client.get_batch(&1).unwrap().merkle_root, second);
}

#[test]
fn test_old_proof_still_verifies_after_a_newer_batch_lands() {
    let (env, client, admin) = setup_env();

    let payment_a = make_id(&env, 10);
    let payment_b = make_id(&env, 20);
    let (root, proof) = two_leaf_tree(&env, &payment_a, &payment_b);

    let batch_id = client.submit_merkle_root(&admin, &root);

    // A later reconciliation cycle replaces the current root.
    client.submit_merkle_root(&admin, &make_id(&env, 30));

    // The historical batch is still addressable and its proof still verifies.
    assert_eq!(client.get_batch(&batch_id).unwrap().merkle_root, root);
    assert!(!client.verify_settlement(&payment_a, &proof));
}

// ---------------------------------------------------------------------------
// Proof depth bound (#431)
// ---------------------------------------------------------------------------

/// Builds a proof of exactly `depth` nodes and the matching root for `leaf`.
fn proof_of_depth(
    env: &Env,
    leaf: &BytesN<32>,
    depth: u32,
) -> (BytesN<32>, soroban_sdk::Vec<MerkleProofNode>) {
    let mut current = leaf.clone();
    let mut proof = soroban_sdk::Vec::new(env);
    for i in 0..depth {
        let sibling = make_id(env, (i as u8).wrapping_add(1));
        let is_left = i % 2 == 0;
        proof.push_back(MerkleProofNode {
            sibling: sibling.clone(),
            is_left,
        });
        current = if is_left {
            hash_pair(env, &sibling, &current)
        } else {
            hash_pair(env, &current, &sibling)
        };
    }
    (current, proof)
}

#[test]
fn test_verify_settlement_accepts_proof_at_max_depth() {
    let (env, client, admin) = setup_env();
    let payment = make_id(&env, 5);
    let leaf = hash_leaf(&env, &payment);
    let (root, proof) = proof_of_depth(&env, &leaf, MAX_PROOF_DEPTH);
    client.submit_merkle_root(&admin, &root);

    assert!(!client.verify_settlement(&payment, &proof));
}

#[test]
#[should_panic(expected = "proof depth exceeds maximum")]
fn test_verify_settlement_rejects_proof_over_max_depth() {
    let (env, client, admin) = setup_env();
    let payment = make_id(&env, 6);
    let leaf = hash_leaf(&env, &payment);
    let (root, proof) = proof_of_depth(&env, &leaf, MAX_PROOF_DEPTH + 1);
    client.submit_merkle_root(&admin, &root);

    // Rejected before any hashing of the over-limit path.
    client.verify_settlement(&payment, &proof);
}
