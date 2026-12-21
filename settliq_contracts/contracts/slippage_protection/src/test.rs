#![cfg(test)]

use crate::{SlippageEvaluation, SlippageProtectionContract, SlippageProtectionContractClient};
use soroban_sdk::{testutils::{Address as _, Events as _}, Address, Env, IntoVal};

fn setup_env() -> (Env, SlippageProtectionContractClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let contract_id = env.register(SlippageProtectionContract, (&admin,));
    let client = SlippageProtectionContractClient::new(&env, &contract_id);

    (env, client, admin)
}

// ── constructor ──────────────────────────────────────────────────────────────

#[test]
fn test_constructor_defaults() {
    let (_env, client, admin) = setup_env();
    assert_eq!(client.get_max_slippage(), 100);
    assert_eq!(client.get_admin(), admin);
}

// ── check_slippage: happy paths ──────────────────────────────────────────────

#[test]
fn test_check_slippage_exact_boundary_passes() {
    // deviation == max_bps (100 bps = 1%) → should NOT revert
    let (_env, client, _admin) = setup_env();
    // actual is exactly 1% below expected: 10_000 → 9_900
    client.check_slippage(&10_000, &9_900);
}

#[test]
fn test_check_slippage_within_tolerance_passes() {
    let (_env, client, _admin) = setup_env();
    // 0.5% deviation — well within 1%
    client.check_slippage(&10_000, &9_950);
}

#[test]
fn test_check_slippage_zero_deviation_passes() {
    let (_env, client, _admin) = setup_env();
    client.check_slippage(&10_000, &10_000);
}

// ── check_slippage: favorable price improvement (issue #257) ─────────────────

#[test]
fn test_check_slippage_positive_improvement_passes() {
    // actual > expected: trader receives MORE than expected → must NOT revert.
    let (_env, client, _admin) = setup_env();
    client.check_slippage(&10_000, &10_500);
}

#[test]
fn test_check_slippage_large_positive_improvement_passes() {
    // Even a large favorable movement must not be treated as slippage.
    let (_env, client, _admin) = setup_env();
    client.check_slippage(&10_000, &20_000);
}

#[test]
fn test_check_slippage_for_pair_positive_improvement_passes() {
    let (env, client, admin) = setup_env();
    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);

    // Tight per-pair limit (50 bps) must not penalize favorable movement.
    client.set_pair_max_slippage(&admin, &token_a, &token_b, &50);
    client.check_slippage_for_pair(&token_a, &token_b, &10_000, &10_500);
}

// ── check_slippage: revert paths ─────────────────────────────────────────────

#[test]
#[should_panic(expected = "SlippageExceeded")]
fn test_check_slippage_one_bps_over_reverts() {
    // deviation == 101 bps → must revert
    let (_env, client, _admin) = setup_env();
    // 101 bps below: 10_000 → 9_899
    client.check_slippage(&10_000, &9_899);
}

#[test]
#[should_panic(expected = "SlippageExceeded")]
fn test_check_slippage_large_deviation_reverts() {
    let (_env, client, _admin) = setup_env();
    client.check_slippage(&10_000, &5_000); // 50% deviation
}

#[test]
#[should_panic(expected = "expected must be > 0")]
fn test_check_slippage_zero_expected_reverts() {
    let (_env, client, _admin) = setup_env();
    client.check_slippage(&0, &100);
}

// ── Issue #410: exact fractional basis-point boundary comparison ─────────────

#[test]
fn test_check_slippage_fractional_boundary_exact_passes() {
    // expected = 10_001, max = 100 bps (1%).
    // Exact boundary: diff * 10_000 == expected * 100.
    // diff = 100.01 → not integral, so use expected = 10_000, diff = 100 (exact).
    // Here we exercise a non-divisible expected where floor division would
    // wrongly accept: expected = 10_001, diff = 100 → 100/10_001 ≈ 0.9999% <= 1%.
    let (_env, client, _admin) = setup_env();
    client.check_slippage(&10_001, &9_901);
}

#[test]
#[should_panic(expected = "SlippageExceeded")]
fn test_check_slippage_fractional_boundary_just_over_reverts() {
    // expected = 10_001, diff = 101 → 101/10_001 ≈ 1.0099% > 1%.
    // Floor division (101 * 10_000 / 10_001 = 100) would have wrongly passed.
    let (_env, client, _admin) = setup_env();
    client.check_slippage(&10_001, &9_900);
}

#[test]
fn test_check_slippage_near_limit_exact_boundary_passes() {
    // Large values near i128 limits must not be distorted by saturation.
    let (_env, client, _admin) = setup_env();
    let expected: i128 = 1_000_000_000_000_000_000_000_000_000_000;
    let actual: i128 = expected - (expected / 100); // exactly 1% below
    client.check_slippage(&expected, &actual);
}

#[test]
#[should_panic(expected = "SlippageExceeded")]
fn test_check_slippage_near_limit_just_over_reverts() {
    let (_env, client, _admin) = setup_env();
    let expected: i128 = 1_000_000_000_000_000_000_000_000_000_000;
    let actual: i128 = expected - (expected / 100) - 1; // just over 1%
    client.check_slippage(&expected, &actual);
}

// ── Issue #413: durable client-facing failure signal ─────────────────────────

#[test]
fn test_evaluate_slippage_distinguishes_tolerance_failure_from_invalid_input() {
    let (_env, client, _admin) = setup_env();

    // Tolerance failure: 101 bps deviation exceeds the 100 bps default.
    assert_eq!(
        client.evaluate_slippage(&10_000, &9_899),
        SlippageEvaluation::ToleranceExceeded
    );

    // Invalid input: expected must be > 0.
    assert_eq!(
        client.evaluate_slippage(&0, &100),
        SlippageEvaluation::InvalidInput
    );

    // Within tolerance: 50 bps deviation.
    assert_eq!(
        client.evaluate_slippage(&10_000, &9_950),
        SlippageEvaluation::WithinTolerance
    );
}

#[test]
fn test_evaluate_slippage_for_pair_uses_pair_override() {
    let (env, client, admin) = setup_env();
    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);

    client.set_pair_max_slippage(&admin, &token_a, &token_b, &50);

    // 80 bps exceeds the 50 bps pair override.
    assert_eq!(
        client.evaluate_slippage_for_pair(&token_b, &token_a, &10_000, &9_920),
        SlippageEvaluation::ToleranceExceeded
    );

    // 30 bps is within the 50 bps pair override.
    assert_eq!(
        client.evaluate_slippage_for_pair(&token_a, &token_b, &10_000, &9_970),
        SlippageEvaluation::WithinTolerance
    );
}
}

// ── set_max_slippage ─────────────────────────────────────────────────────────

#[test]
fn test_admin_can_tighten_slippage() {
    let (_env, client, admin) = setup_env();
    client.set_max_slippage(&admin, &50); // tighten to 0.5%
    assert_eq!(client.get_max_slippage(), 50);
}

#[test]
fn test_admin_can_relax_slippage() {
    let (_env, client, admin) = setup_env();
    client.set_max_slippage(&admin, &300); // relax to 3%
    assert_eq!(client.get_max_slippage(), 300);
}

#[test]
#[should_panic(expected = "bps must be <= 10000")]
fn test_admin_cannot_set_slippage_above_bps_denominator() {
    let (_env, client, admin) = setup_env();
    client.set_max_slippage(&admin, &10_001);
}

#[test]
fn test_tightened_slippage_rejects_previously_valid_swap() {
    let (_env, client, admin) = setup_env();
    // 0.8% deviation passes at default 1%
    client.check_slippage(&10_000, &9_920);
    // tighten to 0.5%
    client.set_max_slippage(&admin, &50);
    // now same deviation should revert — tested separately below
    assert_eq!(client.get_max_slippage(), 50);
}

#[test]
#[should_panic(expected = "SlippageExceeded")]
fn test_tightened_slippage_reverts_swap() {
    let (_env, client, admin) = setup_env();
    client.set_max_slippage(&admin, &50); // 0.5%
                                          // 0.8% deviation → should now revert
    client.check_slippage(&10_000, &9_920);
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_non_admin_cannot_set_slippage() {
    let (env, client, _admin) = setup_env();
    let random = Address::generate(&env);
    client.set_max_slippage(&random, &200);
}

#[test]
#[should_panic(expected = "bps must be <= 10000")]
fn test_set_max_slippage_rejects_out_of_range_bps() {
    let (_env, client, admin) = setup_env();
    client.set_max_slippage(&admin, &10_001);
}

// ── Issue #24: commutative pair slippage lookup ───────────────────────────────

#[test]
fn test_set_pair_and_query_same_order() {
    let (env, client, admin) = setup_env();
    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);

    client.set_pair_max_slippage(&admin, &token_a, &token_b, &200);
    // Querying (A, B) must return the configured value.
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_b), 200);
}

#[test]
fn test_set_pair_ab_query_reversed_ba() {
    let (env, client, admin) = setup_env();
    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);

    // Store with (A, B) order.
    client.set_pair_max_slippage(&admin, &token_a, &token_b, &200);

    // Querying (B, A) must return the same value — lookup is commutative.
    assert_eq!(client.get_pair_max_slippage(&token_b, &token_a), 200);
}

#[test]
fn test_set_pair_ba_query_reversed_ab() {
    let (env, client, admin) = setup_env();
    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);

    // Store with (B, A) order.
    client.set_pair_max_slippage(&admin, &token_b, &token_a, &150);

    // Querying (A, B) must return the same value.
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_b), 150);
}

// ── Issue #411: explicit overrides vs inherited defaults ─────────────────────

#[test]
fn test_pair_override_presence_unset_explicit_and_removed() {
    let (env, client, admin) = setup_env();
    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);

    // Unset: no explicit override, effective value inherits the global default.
    assert!(!client.has_pair_max_slippage_override(&token_a, &token_b));
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_b), 100);

    // Explicit override equal to the current global default is still explicit.
    client.set_pair_max_slippage(&admin, &token_a, &token_b, &100);
    assert!(client.has_pair_max_slippage_override(&token_a, &token_b));
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_b), 100);

    // Removing the override clears explicit presence and falls back to default.
    client.remove_pair_max_slippage(&admin, &token_a, &token_b);
    assert!(!client.has_pair_max_slippage_override(&token_a, &token_b));
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_b), 100);
}

#[test]
fn test_pair_override_reaction_to_global_default_update() {
    let (env, client, admin) = setup_env();
    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);

    // Unset pair inherits the global default and follows global updates.
    client.set_max_slippage(&admin, &250);
    assert!(!client.has_pair_max_slippage_override(&token_a, &token_b));
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_b), 250);

    // Explicit override equal to the old default stays pinned after global update.
    client.set_pair_max_slippage(&admin, &token_a, &token_b, &250);
    client.set_max_slippage(&admin, &400);
    assert!(client.has_pair_max_slippage_override(&token_a, &token_b));
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_b), 250);

    // Removed override falls back to the new global default.
    client.remove_pair_max_slippage(&admin, &token_a, &token_b);
    assert!(!client.has_pair_max_slippage_override(&token_a, &token_b));
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_b), 400);
}

#[test]
#[should_panic(expected = "SlippageExceeded")]
fn test_check_slippage_for_pair_reversed_order_enforces_override() {
    let (env, client, admin) = setup_env();
    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);

    // Set a tight per-pair limit (50 bps) for (A, B).
    client.set_pair_max_slippage(&admin, &token_a, &token_b, &50);

    // A 0.8% deviation (80 bps) exceeds 50 bps regardless of argument order.
    // Querying (B, A) must apply the override, not the global default (100 bps).
    client.check_slippage_for_pair(&token_b, &token_a, &10_000, &9_920);
}

#[test]
fn test_pair_override_does_not_affect_other_pairs() {
    let (env, client, admin) = setup_env();
    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);
    let token_c = Address::generate(&env);

    // Set tight override for (A, B).
    client.set_pair_max_slippage(&admin, &token_a, &token_b, &50);

    // Pair (A, C) must still use the global default (100 bps).
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_c), 100);
}
// ── Issue #412: bounded pair policy registry ─────────────────────────────────

#[test]
fn test_pair_policy_registry_at_capacity_remains_manageable() {
    let (env, client, admin) = setup_env();
    let max_pairs = client.get_max_pair_policies();
    assert!(max_pairs > 0);

    let mut first_a = Address::generate(&env);
    let mut first_b = Address::generate(&env);
    for i in 0..max_pairs {
        let a = Address::generate(&env);
        let b = Address::generate(&env);
        if i == 0 {
            first_a = a.clone();
            first_b = b.clone();
        }
        client.set_pair_max_slippage(&admin, &a, &b, &50);
    }

    // At capacity, canonical lookup (both orders) still works.
    assert_eq!(client.get_pair_max_slippage(&first_a, &first_b), 50);
    assert_eq!(client.get_pair_max_slippage(&first_b, &first_a), 50);

    // Updating an existing pair at capacity is allowed.
    client.set_pair_max_slippage(&admin, &first_a, &first_b, &75);
    assert_eq!(client.get_pair_max_slippage(&first_a, &first_b), 75);

    // Removal frees a slot and restores the global default.
    client.remove_pair_max_slippage(&admin, &first_a, &first_b);
    assert_eq!(client.get_pair_max_slippage(&first_a, &first_b), 100);

    // A new pair can now be registered.
    let new_a = Address::generate(&env);
    let new_b = Address::generate(&env);
    client.set_pair_max_slippage(&admin, &new_a, &new_b, &60);
    assert_eq!(client.get_pair_max_slippage(&new_a, &new_b), 60);
}

#[test]
#[should_panic(expected = "PairPolicyLimitReached")]
fn test_pair_policy_registry_rejects_overflow() {
    let (env, client, admin) = setup_env();
    let max_pairs = client.get_max_pair_policies();

    for _ in 0..max_pairs {
        let a = Address::generate(&env);
        let b = Address::generate(&env);
        client.set_pair_max_slippage(&admin, &a, &b, &50);
    }

    // One more distinct pair exceeds the roster limit.
    let extra_a = Address::generate(&env);
    let extra_b = Address::generate(&env);
    client.set_pair_max_slippage(&admin, &extra_a, &extra_b, &50);
}

#[test]
fn test_remove_pair_policy_is_commutative_and_idempotent() {
    let (env, client, admin) = setup_env();
    let token_a = Address::generate(&env);
    let token_b = Address::generate(&env);

    client.set_pair_max_slippage(&admin, &token_a, &token_b, &50);
    // Remove using reversed order — canonical removal must still apply.
    client.remove_pair_max_slippage(&admin, &token_b, &token_a);
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_b), 100);

    // Removing a non-existent pair is a no-op.
    client.remove_pair_max_slippage(&admin, &token_a, &token_b);
    assert_eq!(client.get_pair_max_slippage(&token_a, &token_b), 100);
}
