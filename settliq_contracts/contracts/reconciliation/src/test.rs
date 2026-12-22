#![cfg(test)]

use crate::{
    AdminTransferredEvent, BatchesArchivedEvent, MerkleProofNode, ReconciliationContract,
    ReconciliationContractClient, ReconciliationSubmittedEvent, SettlementVerification,
    MAX_PROOF_DEPTH,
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

fn hash_leaf(env: &Env, payment_id: &BytesN<32>) -> BytesN<32> {
    ReconciliationContract::hash_leaf(env, payment_id)
}
fn hash_pair(env: &Env, left: &BytesN<32>, right: &BytesN<32>) -> BytesN<32> {
    ReconciliationContract::hash_pair(env, left, right)
}

#[test]
fn test_admin_can_submit_merkle_root_and_store_batch() {
    let (env, client, admin) = setup_env();
    env.ledger().set_sequence_number(50);
    env.ledger().set_timestamp(1_710_000_000);

    let payment_a = make_id(&env, 1);
    let payment_b = make_id(&env, 2);
    let root = hash_pair(
        &env,
        &hash_leaf(&env, &payment_a),
        &hash_leaf(&env, &payment_b),
    );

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

// ---------------------------------------------------------------------------
// Cross-language Merkle proof fixtures (#404)
// ---------------------------------------------------------------------------

extern crate std;

fn hex_to_bytes32(env: &Env, hex: &str) -> BytesN<32> {
    assert_eq!(hex.len(), 64, "expected 32-byte hex string");
    let mut out = [0u8; 32];
    let bytes = hex.as_bytes();
    for i in 0..32 {
        let hi = (bytes[i * 2] as char).to_digit(16).unwrap() as u8;
        let lo = (bytes[i * 2 + 1] as char).to_digit(16).unwrap() as u8;
        out[i] = (hi << 4) | lo;
    }
    BytesN::from_array(env, &out)
}

#[derive(Debug)]
struct FixtureCase {
    name: &'static str,
    payment_id: &'static str,
    proof: std::vec::Vec<(&'static str, bool)>,
    expected_valid: bool,
}

#[derive(Debug)]
struct FixtureTree {
    name: &'static str,
    leaf_order: std::vec::Vec<&'static str>,
    leaf_hashes: std::vec::Vec<&'static str>,
    expected_root: &'static str,
    cases: std::vec::Vec<FixtureCase>,
}

fn parse_fixture_trees(json: &'static str) -> std::vec::Vec<FixtureTree> {
    // Minimal deterministic parser for the tracked v1 fixture JSON so tests
    // consume the exact same file as `fixtures/verify_vectors.mjs` without
    // adding a `serde_json` dev-dependency.
    let mut trees = std::vec::Vec::new();

    for tree_block in json.split("\"expected_root\": \"").skip(1) {
        let expected_root = tree_block.split('"').next().unwrap();
        let before_root = &json[..json.find(tree_block).unwrap()];
        let tree_section = before_root.rsplit("\"name\": \"").next().unwrap();
        let tree_name = tree_section.split('"').next().unwrap();

        let leaf_order_str = tree_section
            .split("\"leaf_order\": [")
            .nth(1)
            .unwrap()
            .split(']')
            .next()
            .unwrap();
        let leaf_order: std::vec::Vec<&'static str> = leaf_order_str
            .split('"')
            .filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()))
            .collect();

        let leaf_hashes_str = tree_section
            .split("\"leaf_hashes\": [")
            .nth(1)
            .unwrap()
            .split(']')
            .next()
            .unwrap();
        let leaf_hashes: std::vec::Vec<&'static str> = leaf_hashes_str
            .split('"')
            .filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()))
            .collect();

        let cases_section = tree_block
            .split("\"cases\": [")
            .nth(1)
            .unwrap()
            .split("\n      ]")
            .next()
            .unwrap();

        let mut cases = std::vec::Vec::new();
        for case_chunk in cases_section.split("\"name\": \"").skip(1) {
            let case_name = case_chunk.split('"').next().unwrap();
            let payment_id = case_chunk
                .split("\"payment_id\": \"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            let proof_str = case_chunk
                .split("\"proof\": [")
                .nth(1)
                .unwrap()
                .split(']')
                .next()
                .unwrap();
            let mut proof = std::vec::Vec::new();
            for node_chunk in proof_str.split("\"sibling\": \"").skip(1) {
                let sibling = node_chunk.split('"').next().unwrap();
                let is_left_str = node_chunk
                    .split("\"is_left\": ")
                    .nth(1)
                    .unwrap()
                    .trim_start();
                let is_left = is_left_str.starts_with("true");
                proof.push((sibling, is_left));
            }
            let expected_valid = case_chunk
                .split("\"expected_valid\": ")
                .nth(1)
                .unwrap()
                .trim_start()
                .starts_with("true");

            cases.push(FixtureCase {
                name: case_name,
                payment_id,
                proof,
                expected_valid,
            });
        }

        trees.push(FixtureTree {
            name: tree_name,
            leaf_order,
            leaf_hashes,
            expected_root,
            cases,
        });
    }

    trees
}

#[test]
fn test_cross_language_merkle_proof_vectors_v1() {
    let fixture_json = include_str!("../fixtures/merkle_proof_vectors.v1.json");
    let trees = parse_fixture_trees(fixture_json);
    assert_eq!(trees.len(), 2, "expected 2 trees in v1 fixture");

    for tree in trees {
        let (env, client, admin) = setup_env();
        assert_eq!(tree.leaf_order.len(), tree.leaf_hashes.len());

        // Verify leaf hashing and ordered tree root construction match the fixture.
        let mut level: std::vec::Vec<BytesN<32>> = std::vec::Vec::new();
        for (leaf_hex, expected_leaf_hash_hex) in
            tree.leaf_order.iter().zip(tree.leaf_hashes.iter())
        {
            let payment_id = hex_to_bytes32(&env, leaf_hex);
            let leaf_hash = hash_leaf(&env, &payment_id);
            assert_eq!(
                leaf_hash,
                hex_to_bytes32(&env, expected_leaf_hash_hex),
                "leaf hash mismatch in tree {}",
                tree.name
            );
            level.push(leaf_hash);
        }
        while level.len() > 1 {
            let mut next = std::vec::Vec::new();
            for pair in level.chunks(2) {
                if pair.len() == 2 {
                    next.push(hash_pair(&env, &pair[0], &pair[1]));
                } else {
                    next.push(pair[0].clone());
                }
            }
            level = next;
        }
        let expected_root = hex_to_bytes32(&env, tree.expected_root);
        assert_eq!(
            level[0], expected_root,
            "root mismatch in tree {}",
            tree.name
        );

        client.submit_merkle_root(&admin, &expected_root);

        for tc in tree.cases {
            let payment_id = hex_to_bytes32(&env, tc.payment_id);
            let mut proof = soroban_sdk::Vec::new(&env);
            for (sibling_hex, is_left) in tc.proof {
                proof.push_back(MerkleProofNode {
                    sibling: hex_to_bytes32(&env, sibling_hex),
                    is_left,
                });
            }

            let inspection = client.inspect_settlement_proof(&payment_id, &proof);
            let mismatch = client.verify_settlement(&payment_id, &proof);
            if tc.expected_valid {
                assert_eq!(
                    inspection,
                    SettlementVerification::Valid,
                    "expected Valid for {}/{}",
                    tree.name,
                    tc.name
                );
                assert!(
                    !mismatch,
                    "expected no mismatch for {}/{}",
                    tree.name, tc.name
                );
            } else {
                assert_eq!(
                    inspection,
                    SettlementVerification::InvalidProof,
                    "expected InvalidProof for {}/{}",
                    tree.name,
                    tc.name
                );
                assert!(mismatch, "expected mismatch for {}/{}", tree.name, tc.name);
            }
        }
    }
}
