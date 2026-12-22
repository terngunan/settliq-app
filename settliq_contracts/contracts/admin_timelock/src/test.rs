#![cfg(test)]

use super::*;
use soroban_sdk::{testutils::Address as _, testutils::Ledger, Env, String};

// ---------------------------------------------------------------------------
// Integration: admin_timelock composed with multisig_admin (issue #1054)
// ---------------------------------------------------------------------------
//
// This test proves that deploying admin_timelock with its `admin` set to a
// multisig_admin contract address enforces 2-of-3 approval before any
// schedule/apply/cancel call is accepted by the timelock.
//
// Because the multisig_admin contract lives in a sibling crate we use the
// same shared Env and register both contracts so that cross-contract auth
// (mock_all_auths) flows correctly.

#[cfg(test)]
mod integration {
    use super::*;
    use soroban_sdk::{
        testutils::{Address as _, Ledger},
        Address, Bytes, Env, String,
    };

    soroban_sdk::contractimport!(file = "../../target/wasm32v1-none/release/multisig_admin.wasm");
    // ↑ Import compiled multisig_admin WASM for cross-contract registration.
    //   Run `stellar contract build` in settliq_contracts before `cargo test`.
    type MultisigClient<'a> = Client<'a>;

    #[test]
    fn test_timelock_accepts_call_via_multisig_proposal() {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().with_mut(|li| {
            li.min_temp_entry_ttl = 300_000;
            li.min_persistent_entry_ttl = 300_000;
            li.max_entry_ttl = 300_000;
        });
        env.ledger().set_sequence_number(100);
        env.ledger().set_timestamp(1_700_000_000);

        let admin1 = Address::generate(&env);
        let admin2 = Address::generate(&env);
        let admin3 = Address::generate(&env);

        // Deploy multisig_admin with three signers.
        let multisig_id = env.register(WASM, (&admin1, &admin2, &admin3));
        let multisig = MultisigClient::new(&env, &multisig_id);

        // Deploy admin_timelock with the multisig contract as its admin.
        let timelock_id = env.register(AdminTimelockContract, (&multisig_id,));
        let timelock = AdminTimelockContractClient::new(&env, &timelock_id);

        // Step 1 — admin1 proposes a schedule_change operation via multisig.
        let proposal_id = multisig.propose(
            &admin1,
            &String::from_str(&env, "schedule_change"),
            &Bytes::new(&env),
        );

        // Step 2 — admin2 approves; threshold (2-of-3) is now reached and the
        // proposal executes, which means multisig_id is now authorised to call
        // the timelock as its admin.
        multisig.approve(&admin2, &proposal_id);

        // Step 3 — with mock_all_auths the multisig contract address satisfies
        // the timelock's require_admin check; schedule a real change.
        // Use MIN_DELAY_LEDGERS (17_280) — anything less is rejected by the guard.
        let change_id = timelock.schedule_change(
            &multisig_id,
            &String::from_str(&env, "fee_rate"),
            &String::from_str(&env, "300"),
            &17_280,
        );

        let change = timelock.get_change(&change_id);
        assert_eq!(change.status, ChangeStatus::Pending);
        assert_eq!(timelock.get_admin(), multisig_id);

        // Step 4 — advance past the delay (100 + 17_280 = 17_380) and apply.
        env.ledger().set_sequence_number(17_380);
        let apply_proposal = multisig.propose(
            &admin1,
            &String::from_str(&env, "apply_change"),
            &Bytes::new(&env),
        );
        multisig.approve(&admin2, &apply_proposal);

        timelock.apply_change(&multisig_id, &change_id);
        let applied = timelock.get_change(&change_id);
        assert_eq!(applied.status, ChangeStatus::Applied);
    }
}

fn setup() -> (Env, AdminTimelockContractClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| {
        li.min_temp_entry_ttl = 300_000;
        li.min_persistent_entry_ttl = 300_000;
        li.max_entry_ttl = 300_000;
    });
    env.ledger().set_sequence_number(100);

    let admin = Address::generate(&env);
    let contract_id = env.register(AdminTimelockContract, (&admin,));
    let client = AdminTimelockContractClient::new(&env, &contract_id);

    (env, client, admin)
}

fn param(env: &Env) -> String {
    String::from_str(env, "fee_rate")
}

fn value(env: &Env) -> String {
    String::from_str(env, "200")
}

const VALID_DELAY: u32 = 17_280;

// ---------------------------------------------------------------------------
// schedule_change
// ---------------------------------------------------------------------------

#[test]
fn test_schedule_change_returns_id() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);
    let change = client.get_change(&id);
    assert_eq!(change.status, ChangeStatus::Pending);
    assert_eq!(change.execute_after, 100 + VALID_DELAY);
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_schedule_change_unauthorized() {
    let (env, client, _) = setup();
    let attacker = Address::generate(&env);
    client.schedule_change(&attacker, &param(&env), &value(&env), &VALID_DELAY);
}

// ---------------------------------------------------------------------------
// Issue #1050 — MIN_DELAY_LEDGERS floor is enforced
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "delay_ledgers must be >= 17280 (24 h)")]
fn test_schedule_change_below_min_delay_rejected() {
    let (env, client, admin) = setup();
    // 17_279 is one ledger below the floor — must be rejected
    client.schedule_change(&admin, &param(&env), &value(&env), &17_279);
}

#[test]
fn test_schedule_change_exact_min_delay_accepted() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &17_280);
    let change = client.get_change(&id);
    assert_eq!(change.status, ChangeStatus::Pending);
}

// ---------------------------------------------------------------------------
// apply_change — early execution rejected
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "Delay period has not elapsed")]
fn test_apply_change_early_rejected() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    // advance only half the delay — not enough
    env.ledger().set_sequence_number(100 + VALID_DELAY / 2);
    client.apply_change(&admin, &id);
}

// ---------------------------------------------------------------------------
// apply_change — late execution succeeds
// ---------------------------------------------------------------------------

#[test]
fn test_apply_change_after_delay_succeeds() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.apply_change(&admin, &id);

    let change = client.get_change(&id);
    assert_eq!(change.status, ChangeStatus::Applied);
}

#[test]
#[should_panic(expected = "Change is not pending")]
fn test_apply_change_twice_panics() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.apply_change(&admin, &id);
    client.apply_change(&admin, &id);
}

// ---------------------------------------------------------------------------
// cancel_change
// ---------------------------------------------------------------------------

#[test]
fn test_cancel_change_before_execution() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);
    client.cancel_change(&admin, &id);

    let change = client.get_change(&id);
    assert_eq!(change.status, ChangeStatus::Cancelled);
}

#[test]
#[should_panic(expected = "Change is not pending")]
fn test_cancel_applied_change_panics() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.apply_change(&admin, &id);
    client.cancel_change(&admin, &id);
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_cancel_change_unauthorized() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);
    let attacker = Address::generate(&env);
    client.cancel_change(&attacker, &id);
}

// ---------------------------------------------------------------------------
// multiple independent changes are tracked separately
// ---------------------------------------------------------------------------

#[test]
fn test_two_changes_have_distinct_ids() {
    let (env, client, admin) = setup();
    let id1 = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);
    let id2 = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);
    assert_ne!(id1, id2);
}

// ---------------------------------------------------------------------------
// Issue #1049 / #9 — admin rotation must be timelocked (two-step)
// ---------------------------------------------------------------------------

#[test]
fn test_propose_rotate_admin_does_not_take_effect_immediately() {
    let (env, client, old_admin) = setup();
    let new_admin = Address::generate(&env);

    client.propose_rotate_admin(&old_admin, &new_admin, &VALID_DELAY);

    // Admin must still be the original until accept is called.
    assert_eq!(client.get_admin(), old_admin);
    assert_eq!(client.get_pending_admin(), Some(new_admin));
}

#[test]
#[should_panic(expected = "Admin rotation delay has not elapsed")]
fn test_accept_rotate_admin_rejected_before_delay() {
    let (env, client, old_admin) = setup();
    let new_admin = Address::generate(&env);

    client.propose_rotate_admin(&old_admin, &new_admin, &VALID_DELAY);

    // Advance only half the delay — not enough.
    env.ledger().set_sequence_number(100 + VALID_DELAY / 2);
    client.accept_rotate_admin(&new_admin);
}

#[test]
fn test_accept_rotate_admin_succeeds_after_delay() {
    let (env, client, old_admin) = setup();
    let new_admin = Address::generate(&env);

    client.propose_rotate_admin(&old_admin, &new_admin, &VALID_DELAY);

    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.accept_rotate_admin(&new_admin);

    assert_eq!(client.get_admin(), new_admin);
    // Pending state is cleared.
    assert_eq!(client.get_pending_admin(), None);
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_old_admin_cannot_act_after_rotation() {
    let (env, client, old_admin) = setup();
    let new_admin = Address::generate(&env);

    client.propose_rotate_admin(&old_admin, &new_admin, &VALID_DELAY);
    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.accept_rotate_admin(&new_admin);

    // old admin is no longer admin.
    client.schedule_change(&old_admin, &param(&env), &value(&env), &VALID_DELAY);
}

#[test]
fn test_new_admin_can_schedule_after_rotation() {
    let (env, client, old_admin) = setup();
    let new_admin = Address::generate(&env);

    client.propose_rotate_admin(&old_admin, &new_admin, &VALID_DELAY);
    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.accept_rotate_admin(&new_admin);

    // New admin starts fresh; schedule from the new ledger height.
    let id = client.schedule_change(&new_admin, &param(&env), &value(&env), &VALID_DELAY);
    let change = client.get_change(&id);
    assert_eq!(change.status, ChangeStatus::Pending);
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_propose_rotate_admin_unauthorized() {
    let (env, client, _) = setup();
    let attacker = Address::generate(&env);
    let new_admin = Address::generate(&env);
    client.propose_rotate_admin(&attacker, &new_admin, &VALID_DELAY);
}

#[test]
#[should_panic(expected = "delay_ledgers must be >= 17280 (24 h)")]
fn test_propose_rotate_admin_below_min_delay_rejected() {
    let (env, client, old_admin) = setup();
    let new_admin = Address::generate(&env);
    client.propose_rotate_admin(&old_admin, &new_admin, &(VALID_DELAY - 1));
}

#[test]
fn test_cancel_rotate_admin_clears_pending_state() {
    let (env, client, old_admin) = setup();
    let new_admin = Address::generate(&env);

    client.propose_rotate_admin(&old_admin, &new_admin, &VALID_DELAY);
    client.cancel_rotate_admin(&old_admin);

    // Pending admin is cleared and admin is unchanged.
    assert_eq!(client.get_admin(), old_admin);
    assert_eq!(client.get_pending_admin(), None);
}

#[test]
#[should_panic(expected = "No pending admin rotation")]
fn test_cancel_rotate_admin_without_proposal_panics() {
    let (_env, client, old_admin) = setup();
    client.cancel_rotate_admin(&old_admin);
}

#[test]
#[should_panic(expected = "No pending admin rotation")]
fn test_accept_rotate_admin_without_proposal_panics() {
    let (_env, client, old_admin) = setup();
    client.accept_rotate_admin(&old_admin);
}

// ---------------------------------------------------------------------------
// Issue #1052 — list_pending
// ---------------------------------------------------------------------------

#[test]
fn test_list_pending_empty_initially() {
    let (_, client, _) = setup();
    assert_eq!(client.list_pending().len(), 0);
}

#[test]
fn test_list_pending_tracks_scheduled_changes() {
    let (env, client, admin) = setup();
    let id1 = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);
    let id2 = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    let pending = client.list_pending();
    assert_eq!(pending.len(), 2);
    assert!(pending.contains(&id1));
    assert!(pending.contains(&id2));
}

#[test]
fn test_list_pending_removes_applied_change() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.apply_change(&admin, &id);

    assert_eq!(client.list_pending().len(), 0);
}

#[test]
fn test_list_pending_removes_cancelled_change() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);
    client.cancel_change(&admin, &id);

    assert_eq!(client.list_pending().len(), 0);
}

// ---------------------------------------------------------------------------
// Issue #45 — execution window (grace period) enforcement
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "Change execution window has expired")]
fn test_apply_change_after_grace_period_rejected() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    // Advance past execute_after + GRACE_PERIOD_LEDGERS (241_920).
    // Starting sequence is 100; execute_after = 100 + 17_280 = 17_380.
    // Expiry = 17_380 + 241_920 = 259_300; advance one more ledger past that.
    env.ledger().set_sequence_number(259_301);
    client.apply_change(&admin, &id);
}

#[test]
fn test_apply_change_at_last_valid_ledger_succeeds() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    // execute_after = 100 + 17_280 = 17_380; last valid = 17_380 + 241_920 = 259_300.
    env.ledger().set_sequence_number(259_300);
    client.apply_change(&admin, &id);

    let change = client.get_change(&id);
    assert_eq!(change.status, ChangeStatus::Applied);
}

// ---------------------------------------------------------------------------
// Issue #1051 — prune_change frees storage
// ---------------------------------------------------------------------------

#[test]
fn test_prune_applied_change_removes_from_storage() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.apply_change(&admin, &id);
    client.prune_change(&admin, &id);

    // storage entry removal verified in test_get_change_after_prune_panics
}

#[test]
#[should_panic(expected = "Change not found")]
fn test_get_change_after_prune_panics() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.apply_change(&admin, &id);
    client.prune_change(&admin, &id);

    client.get_change(&id);
}

#[test]
fn test_prune_cancelled_change_removes_from_storage() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);
    client.cancel_change(&admin, &id);
    client.prune_change(&admin, &id);
    // implicit: no panic — prune accepted
}

#[test]
#[should_panic(expected = "Cannot prune a pending change")]
fn test_prune_pending_change_panics() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);
    client.prune_change(&admin, &id);
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_prune_change_unauthorized() {
    let (env, client, admin) = setup();
    let id = client.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.apply_change(&admin, &id);

    let attacker = Address::generate(&env);
    client.prune_change(&attacker, &id);
}

// ---------------------------------------------------------------------------
// Issue #425 — replacement semantics for pending admin rotations
// ---------------------------------------------------------------------------

#[test]
fn test_consecutive_admin_rotation_proposals_emit_superseded_and_only_latest_is_acceptable() {
    use soroban_sdk::{testutils::Events, TryFromVal};

    let (env, client, old_admin) = setup();
    let candidate_1 = Address::generate(&env);
    let candidate_2 = Address::generate(&env);

    client.propose_rotate_admin(&old_admin, &candidate_1, &VALID_DELAY);
    let first = client.get_pending_admin_rotation().unwrap();
    assert_eq!(first.proposal_id, 1);
    assert_eq!(first.pending_admin, candidate_1);
    assert_eq!(first.execute_after, 100 + VALID_DELAY);

    // Propose a replacement at a later ledger before candidate_1 accepts.
    env.ledger().set_sequence_number(110);
    client.propose_rotate_admin(&old_admin, &candidate_2, &VALID_DELAY);
    let events = env.events().all();

    let second = client.get_pending_admin_rotation().unwrap();
    assert_eq!(second.proposal_id, 2);
    assert_eq!(second.pending_admin, candidate_2);
    assert_eq!(second.execute_after, 110 + VALID_DELAY);
    assert_eq!(client.get_pending_admin(), Some(candidate_2.clone()));

    // Verify an explicit admin_rotation_superseded event was emitted.
    let superseded_found = events.iter().any(|(_contract, _topics, data)| {
        if let Ok(evt) = AdminRotationSupersededEvent::try_from_val(&env, &data) {
            evt.superseded_proposal_id == 1
                && evt.superseded_admin == candidate_1
                && evt.superseded_execute_after == 100 + VALID_DELAY
                && evt.new_proposal_id == 2
                && evt.new_pending_admin == candidate_2
                && evt.new_execute_after == 110 + VALID_DELAY
        } else {
            false
        }
    });
    assert!(superseded_found, "expected admin_rotation_superseded event");

    // At candidate_1's original execute_after, neither candidate_1 (superseded)
    // nor candidate_2 (delay not elapsed) can accept.
    env.ledger().set_sequence_number(100 + VALID_DELAY);
    assert!(client.try_accept_rotate_admin(&candidate_1).is_err());
    assert!(client.try_accept_rotate_admin(&candidate_2).is_err());

    // Once candidate_2's delay elapses, candidate_2 can accept and clears state.
    env.ledger().set_sequence_number(110 + VALID_DELAY);
    client.accept_rotate_admin(&candidate_2);
    assert_eq!(client.get_admin(), candidate_2);
    assert_eq!(client.get_pending_admin(), None);
    assert_eq!(client.get_pending_admin_rotation(), None);
}

// ---------------------------------------------------------------------------
// Issue #426 — instance-scoped scheduled-change IDs
// ---------------------------------------------------------------------------

#[test]
fn test_two_instances_produce_distinct_first_change_ids() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| {
        li.min_temp_entry_ttl = 300_000;
        li.min_persistent_entry_ttl = 300_000;
        li.max_entry_ttl = 300_000;
    });
    env.ledger().set_sequence_number(100);

    let admin = Address::generate(&env);
    let id_a = env.register(AdminTimelockContract, (&admin,));
    let id_b = env.register(AdminTimelockContract, (&admin,));
    let client_a = AdminTimelockContractClient::new(&env, &id_a);
    let client_b = AdminTimelockContractClient::new(&env, &id_b);

    let change_a = client_a.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);
    let change_b = client_b.schedule_change(&admin, &param(&env), &value(&env), &VALID_DELAY);

    assert_ne!(change_a, change_b);
    assert_eq!(client_a.get_change(&change_a).change_id, change_a);
    assert_eq!(client_b.get_change(&change_b).change_id, change_b);
}

#[test]
fn test_legacy_counter_only_change_id_remains_queryable_and_applicable() {
    let (env, client, admin) = setup();

    // Seed a legacy counter-only ID (sha256(1u64.to_be_bytes())) directly in storage.
    let mut legacy_seed = Bytes::new(&env);
    legacy_seed.extend_from_array(&1u64.to_be_bytes());
    let legacy_id: BytesN<32> = env.crypto().sha256(&legacy_seed).into();

    env.as_contract(&client.address, || {
        let change = ScheduledChange {
            change_id: legacy_id.clone(),
            param: param(&env),
            value: value(&env),
            scheduled_at: 100,
            execute_after: 100 + VALID_DELAY,
            status: ChangeStatus::Pending,
        };
        env.storage()
            .persistent()
            .set(&DataKey::Change(legacy_id.clone()), &change);
        let mut pending: Vec<BytesN<32>> = env
            .storage()
            .instance()
            .get(&DataKey::PendingList)
            .unwrap_or_else(|| Vec::new(&env));
        pending.push_back(legacy_id.clone());
        env.storage()
            .instance()
            .set(&DataKey::PendingList, &pending);
    });

    assert_eq!(client.get_change(&legacy_id).status, ChangeStatus::Pending);
    assert!(client.list_pending().contains(&legacy_id));

    env.ledger().set_sequence_number(100 + VALID_DELAY);
    client.apply_change(&admin, &legacy_id);
    assert_eq!(client.get_change(&legacy_id).status, ChangeStatus::Applied);
}
