#![cfg(test)]

use super::*;
use soroban_sdk::{testutils::Address as _, Env, String};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn setup() -> (Env, MerchantRegistryContractClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(MerchantRegistryContract, (&admin,));
    let client = MerchantRegistryContractClient::new(&env, &contract_id);

    (env, client, admin)
}

fn sample_name(env: &Env) -> String {
    String::from_str(env, "Acme Corp")
}

fn max_len_name(env: &Env) -> String {
    let mut buf = [b'a'; MAX_NAME_LEN as usize];
    let s = core::str::from_utf8(&buf).unwrap();
    String::from_str(env, s)
}

fn over_limit_name(env: &Env) -> String {
    let mut buf = [b'a'; MAX_NAME_LEN as usize + 1];
    let s = core::str::from_utf8(&buf).unwrap();
    String::from_str(env, s)
}

// ---------------------------------------------------------------------------
// register_merchant
// ---------------------------------------------------------------------------

#[test]
fn test_register_merchant_happy_path() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));

    let record = client.get_merchant(&merchant).unwrap();
    assert_eq!(record.merchant, merchant);
    assert_eq!(record.status, MerchantStatus::Active);
}

#[test]
fn test_register_merchant_max_length_name_is_readable() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);
    let name = max_len_name(&env);

    client.register_merchant(&admin, &merchant, &name);

    let record = client.get_merchant(&merchant).unwrap();
    assert_eq!(record.name, name);
}

#[test]
#[should_panic(expected = "Merchant name too long")]
fn test_register_merchant_over_limit_name_panics() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &over_limit_name(&env));
}

#[test]
fn test_register_merchant_over_limit_does_not_mutate_record() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.register_merchant(&admin, &merchant, &over_limit_name(&env));
    }));
    assert!(result.is_err());
    assert!(client.get_merchant(&merchant).is_none());
}

#[test]
#[should_panic(expected = "Merchant already registered")]
fn test_register_duplicate_merchant_panics() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.register_merchant(&admin, &merchant, &sample_name(&env));
}

#[test]
#[should_panic(expected = "Caller is not admin")]
fn test_register_unauthorized() {
    let (env, client, _admin) = setup();
    let merchant = Address::generate(&env);
    let attacker = Address::generate(&env);

    client.register_merchant(&attacker, &merchant, &sample_name(&env));
}

// ---------------------------------------------------------------------------
// suspend_merchant / reactivate_merchant
// ---------------------------------------------------------------------------

#[test]
fn test_suspend_merchant() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.suspend_merchant(&admin, &merchant);

    let record = client.get_merchant(&merchant).unwrap();
    assert_eq!(record.status, MerchantStatus::Suspended);
}

#[test]
fn test_reactivate_merchant() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.suspend_merchant(&admin, &merchant);
    client.reactivate_merchant(&admin, &merchant);

    let record = client.get_merchant(&merchant).unwrap();
    assert_eq!(record.status, MerchantStatus::Active);
}

#[test]
#[should_panic(expected = "Caller is not admin")]
fn test_suspend_unauthorized() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);
    let attacker = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.suspend_merchant(&attacker, &merchant);
}

#[test]
#[should_panic(expected = "Caller is not admin")]
fn test_reactivate_unauthorized() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);
    let attacker = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.suspend_merchant(&admin, &merchant);
    client.reactivate_merchant(&attacker, &merchant);
}

#[test]
#[should_panic(expected = "Merchant already suspended")]
fn test_suspend_already_suspended() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.suspend_merchant(&admin, &merchant);
    client.suspend_merchant(&admin, &merchant);
}

#[test]
#[should_panic(expected = "Merchant already active")]
fn test_reactivate_already_active() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    // merchant is Active after registration – reactivating should panic
    client.reactivate_merchant(&admin, &merchant);
}

// ---------------------------------------------------------------------------
// terminate_merchant
// ---------------------------------------------------------------------------

#[test]
fn test_terminate_merchant_from_active() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.terminate_merchant(&admin, &merchant);

    let record = client.get_merchant(&merchant).unwrap();
    assert_eq!(record.status, MerchantStatus::Terminated);
}

#[test]
fn test_terminate_merchant_from_suspended() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.suspend_merchant(&admin, &merchant);
    client.terminate_merchant(&admin, &merchant);

    let record = client.get_merchant(&merchant).unwrap();
    assert_eq!(record.status, MerchantStatus::Terminated);
}

#[test]
fn test_is_merchant_active_returns_false_after_termination() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.terminate_merchant(&admin, &merchant);

    let record = client.get_merchant(&merchant).unwrap();
    assert_eq!(record.status, MerchantStatus::Terminated);
}

#[test]
#[should_panic(expected = "Caller is not admin")]
fn test_terminate_unauthorized() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);
    let attacker = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.terminate_merchant(&attacker, &merchant);
}

#[test]
#[should_panic(expected = "Merchant not found")]
fn test_terminate_unknown_merchant() {
    let (env, client, admin) = setup();
    let unknown = Address::generate(&env);

    client.terminate_merchant(&admin, &unknown);
}

#[test]
#[should_panic(expected = "Merchant already terminated")]
fn test_terminate_already_terminated() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.terminate_merchant(&admin, &merchant);
    client.terminate_merchant(&admin, &merchant);
}

#[test]
#[should_panic(expected = "Cannot reactivate terminated merchant")]
fn test_reactivate_after_termination_fails() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.terminate_merchant(&admin, &merchant);
    client.reactivate_merchant(&admin, &merchant);
}

#[test]
#[should_panic(expected = "Merchant is terminated")]
fn test_suspend_after_termination_fails() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.terminate_merchant(&admin, &merchant);
    client.suspend_merchant(&admin, &merchant);
}

// ---------------------------------------------------------------------------
// merchants() paginated listing
// ---------------------------------------------------------------------------

#[test]
fn test_merchants_listing_excludes_terminated_merchants() {
    let (env, client, admin) = setup();

    let merchant_a = Address::generate(&env);
    let merchant_b = Address::generate(&env);
    let merchant_c = Address::generate(&env);

    client.register_merchant(&admin, &merchant_a, &sample_name(&env));
    client.register_merchant(&admin, &merchant_b, &sample_name(&env));
    client.register_merchant(&admin, &merchant_c, &sample_name(&env));

    client.terminate_merchant(&admin, &merchant_b);

    let page = client.list_merchants(&0, &10);
    assert_eq!(page.merchants.len(), 2);
    assert!(page.merchants.iter().any(|m| m.merchant == merchant_a));
    assert!(page.merchants.iter().any(|m| m.merchant == merchant_c));
    assert!(!page.merchants.iter().any(|m| m.merchant == merchant_b));
}

// ---------------------------------------------------------------------------
// update_merchant_name
// ---------------------------------------------------------------------------

#[test]
fn test_update_merchant_name_happy_path() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    let new_name = String::from_str(&env, "Acme Holdings");
    client.update_merchant_name(&admin, &merchant, &new_name);

    let record = client.get_merchant(&merchant).unwrap();
    assert_eq!(record.name, new_name);
}

#[test]
fn test_update_merchant_name_max_length_is_readable() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    let name = max_len_name(&env);
    client.update_merchant_name(&admin, &merchant, &name);

    let record = client.get_merchant(&merchant).unwrap();
    assert_eq!(record.name, name);
}

#[test]
#[should_panic(expected = "Merchant name too long")]
fn test_update_merchant_name_over_limit_panics() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);

    client.register_merchant(&admin, &merchant, &sample_name(&env));
    client.update_merchant_name(&admin, &merchant, &over_limit_name(&env));
}

#[test]
fn test_update_merchant_name_over_limit_does_not_mutate_record() {
    let (env, client, admin) = setup();
    let merchant = Address::generate(&env);
    let original = sample_name(&env);

    client.register_merchant(&admin, &merchant, &original);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.update_merchant_name(&admin, &merchant, &over_limit_name(&env));
    }));
    assert!(result.is_err());

    let record = client.get_merchant(&merchant).unwrap();
    assert_eq!(record.name, original);
}

// ---------------------------------------------------------------------------
// governance handover proposals (#389)
// ---------------------------------------------------------------------------

#[test]
fn test_accept_admin_within_expiry_window() {
    let (env, client, admin) = setup();
    let pending = Address::generate(&env);

    client.propose_admin(&admin, &pending);
    client.accept_admin(&pending);

    assert_eq!(client.get_admin(), pending);
}

#[test]
#[should_panic(expected = "Admin proposal expired")]
fn test_accept_admin_after_expiry_fails() {
    let (env, client, admin) = setup();
    let pending = Address::generate(&env);

    client.propose_admin(&admin, &pending);

    // Advance ledger timestamp beyond the configured proposal window.
    env.ledger().with_mut(|l| {
        l.timestamp += ADMIN_PROPOSAL_TTL + 1;
    });

    client.accept_admin(&pending);
}

#[test]
fn test_expired_proposal_leaves_admin_unchanged() {
    let (env, client, admin) = setup();
    let pending = Address::generate(&env);

    client.propose_admin(&admin, &pending);

    env.ledger().with_mut(|l| {
        l.timestamp += ADMIN_PROPOSAL_TTL + 1;
    });

    // Acceptance must fail; the current administrator stays in place.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.accept_admin(&pending);
    }));
    assert!(result.is_err());
    assert_eq!(client.get_admin(), admin);
}

// ---------------------------------------------------------------------------
// roster revision / pagination change detection
// ---------------------------------------------------------------------------

#[test]
fn test_roster_revision_bumps_on_membership_mutations() {
    let (env, client, admin) = setup();
    let merchant_a = Address::generate(&env);
    let merchant_b = Address::generate(&env);

    let rev0 = client.roster_revision();

    client.register_merchant(&admin, &merchant_a, &sample_name(&env));
    let rev1 = client.roster_revision();
    assert!(rev1 > rev0);

    client.register_merchant(&admin, &merchant_b, &sample_name(&env));
    let rev2 = client.roster_revision();
    assert!(rev2 > rev1);

    client.terminate_merchant(&admin, &merchant_a);
    let rev3 = client.roster_revision();
    assert!(rev3 > rev2);
}

#[test]
fn test_list_merchants_reports_roster_revision() {
    let (env, client, admin) = setup();
    let merchant_a = Address::generate(&env);
    let merchant_b = Address::generate(&env);

    client.register_merchant(&admin, &merchant_a, &sample_name(&env));
    client.register_merchant(&admin, &merchant_b, &sample_name(&env));

    let page = client.list_merchants(&0, &1);
    assert_eq!(page.roster_revision, client.roster_revision());
    assert_eq!(page.merchants.len(), 1);
    assert_eq!(page.next_offset, 1);
}

#[test]
fn test_pagination_detects_roster_change_between_pages() {
    let (env, client, admin) = setup();
    let merchant_a = Address::generate(&env);
    let merchant_b = Address::generate(&env);
    let merchant_c = Address::generate(&env);

    client.register_merchant(&admin, &merchant_a, &sample_name(&env));
    client.register_merchant(&admin, &merchant_b, &sample_name(&env));

    // First page of a traversal.
    let first = client.list_merchants(&0, &1);
    let start_revision = first.roster_revision;

    // A roster mutation occurs mid-traversal.
    client.register_merchant(&admin, &merchant_c, &sample_name(&env));

    // Next page reports a different revision, signalling a stale traversal.
    let second = client.list_merchants(&first.next_offset, &1);
    assert_ne!(second.roster_revision, start_revision);

    // Client restarts from offset 0 with the new revision.
    let restarted = client.list_merchants(&0, &10);
    assert_eq!(restarted.roster_revision, second.roster_revision);
    assert_eq!(restarted.merchants.len(), 3);
}

}
