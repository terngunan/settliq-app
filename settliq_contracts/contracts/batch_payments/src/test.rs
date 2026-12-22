#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::Address as _, testutils::Events, Address, Env, IntoVal, String, Symbol, TryFromVal,
};

fn make_payment(env: &Env, amount: i128, memo: &str) -> PaymentInput {
    PaymentInput {
        amount,
        memo: String::from_str(env, memo),
        customer: None,
    }
}

fn batch_summaries(env: &Env) -> soroban_sdk::Vec<BatchCreatedEvent> {
    let topic: soroban_sdk::Vec<soroban_sdk::Val> =
        (Symbol::new(env, "BATCH"), Symbol::new(env, "batch_created")).into_val(env);
    let mut summaries = soroban_sdk::vec![env];
    for event in env.events().all().iter() {
        if event.1 == topic {
            summaries.push_back(BatchCreatedEvent::try_from_val(env, &event.2).unwrap());
        }
    }
    summaries
}

fn deploy_and_init(
    env: &Env,
    min_amount: i128,
    max_amount: i128,
) -> (BatchPaymentContractClient<'_>, Address) {
    let admin = Address::generate(env);
    let contract_id = env.register(BatchPaymentContract, (&admin, &min_amount, &max_amount));
    let client = BatchPaymentContractClient::new(env, &contract_id);
    (client, admin)
}

fn req(env: &Env, n: u8) -> BytesN<32> {
    BytesN::from_array(env, &[n; 32])
}

#[test]
fn test_batch_of_1_payment() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![&env, make_payment(&env, 1000, "order-1")];

    let ids = client.create_batch(&merchant, &req(&env, 1), &payments);
    assert_eq!(ids.len(), 1);
}

#[test]
fn test_batch_of_10_payments() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    let merchant = Address::generate(&env);
    let mut payments = soroban_sdk::vec![&env];
    for i in 0..10_u32 {
        payments.push_back(make_payment(&env, (i as i128 + 1) * 100, "order"));
    }

    let ids = client.create_batch(&merchant, &req(&env, 2), &payments);
    assert_eq!(ids.len(), 10);
}

#[test]
fn test_batch_of_20_payments() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    let merchant = Address::generate(&env);
    let mut payments = soroban_sdk::vec![&env];
    for i in 0..20_u32 {
        payments.push_back(make_payment(&env, (i as i128 + 1) * 50, "batch-item"));
    }

    let ids = client.create_batch(&merchant, &req(&env, 3), &payments);
    assert_eq!(ids.len(), 20);
}

#[test]
#[should_panic(expected = "batch exceeds maximum")]
fn test_batch_over_20_reverts() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    let merchant = Address::generate(&env);
    let mut payments = soroban_sdk::vec![&env];
    for i in 0..21_u32 {
        payments.push_back(make_payment(&env, (i as i128 + 1) * 10, "over-limit"));
    }

    client.create_batch(&merchant, &req(&env, 4), &payments);
}

#[test]
#[should_panic(expected = "outside configured limits")]
fn test_amount_below_min_reverts_entire_batch() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    let merchant = Address::generate(&env);
    // First item is valid, second has zero amount — entire batch must revert.
    let payments = soroban_sdk::vec![
        &env,
        make_payment(&env, 500, "valid"),
        PaymentInput {
            amount: 0,
            memo: String::from_str(&env, "invalid"),
            customer: None,
        },
    ];

    client.create_batch(&merchant, &req(&env, 5), &payments);
}

#[test]
#[should_panic(expected = "memo must not be empty")]
fn test_empty_memo_reverts_entire_batch() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![
        &env,
        PaymentInput {
            amount: 100,
            memo: String::from_str(&env, ""),
            customer: None,
        },
    ];

    client.create_batch(&merchant, &req(&env, 6), &payments);
}

#[test]
fn test_payment_created_events_emitted() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![
        &env,
        make_payment(&env, 100, "item-a"),
        make_payment(&env, 200, "item-b"),
        make_payment(&env, 300, "item-c"),
    ];

    let ids = client.create_batch(&merchant, &req(&env, 7), &payments);
    assert_eq!(ids.len(), 3);

    let events = env.events().all();
    assert_eq!(events.len(), 4);
}

#[test]
fn test_indexer_reconstructs_two_batches_with_stable_order() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![
        &env,
        make_payment(&env, 100, "same"),
        make_payment(&env, 100, "same"),
        make_payment(&env, 100, "same"),
    ];

    let first_ids = client.create_batch(&merchant, &payments);
    let first_summaries = batch_summaries(&env);
    let second_ids = client.create_batch(&merchant, &payments);
    let second_summaries = batch_summaries(&env);

    assert_eq!(first_summaries.len(), 1);
    assert_eq!(second_summaries.len(), 1);
    let first = first_summaries.get(0).unwrap();
    let second = second_summaries.get(0).unwrap();
    assert_ne!(first.batch_id, second.batch_id);
    assert_eq!(first.merchant, merchant);
    assert_eq!(second.merchant, merchant);
    assert_eq!(first.count, 3);
    assert_eq!(second.count, 3);
    assert_eq!(first.payment_ids, first_ids);
    assert_eq!(second.payment_ids, second_ids);

    for id in first.payment_ids.iter() {
        assert!(!second.payment_ids.contains(&id));
    }
}

#[test]
fn test_max_batch_size_is_20() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);
    assert_eq!(client.max_batch_size(), 20);
}

#[test]
fn test_get_payment_returns_record_after_create_batch() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![
        &env,
        make_payment(&env, 500, "order-abc"),
        make_payment(&env, 750, "order-def"),
    ];

    let ids = client.create_batch(&merchant, &req(&env, 8), &payments);
    assert_eq!(ids.len(), 2);

    let id0 = ids.get(0).unwrap();
    let record0 = client.get_payment(&id0).unwrap();
    assert_eq!(record0.id, id0);
    assert_eq!(record0.amount, 500);
    assert_eq!(record0.memo, String::from_str(&env, "order-abc"));
    assert_eq!(record0.merchant, merchant);

    let id1 = ids.get(1).unwrap();
    let record1 = client.get_payment(&id1).unwrap();
    assert_eq!(record1.id, id1);
    assert_eq!(record1.amount, 750);
    assert_eq!(record1.memo, String::from_str(&env, "order-def"));
    assert_eq!(record1.merchant, merchant);
}

#[test]
fn test_admin_can_set_max_batch_size() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    assert_eq!(client.max_batch_size(), 20);
    client.set_max_batch_size(&10);
    assert_eq!(client.max_batch_size(), 10);
}

#[test]
#[should_panic(expected = "max batch size out of range")]
fn test_set_max_batch_size_above_ceiling_reverts() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    client.set_max_batch_size(&(MAX_BATCH_CEILING + 1));
}

#[test]
fn test_set_max_batch_size_at_ceiling_succeeds() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);

    client.set_max_batch_size(&MAX_BATCH_CEILING);
    assert_eq!(client.max_batch_size(), MAX_BATCH_CEILING);
}

#[test]
#[should_panic(expected = "outside configured limits")]
fn test_amount_min_minus_1_reverts() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 100, 1_000);
    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![&env, make_payment(&env, 99, "below-min")];
    client.create_batch(&merchant, &req(&env, 9), &payments);
}

#[test]
fn test_amount_equal_min_succeeds() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 100, 1_000);
    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![&env, make_payment(&env, 100, "at-min")];
    let ids = client.create_batch(&merchant, &req(&env, 10), &payments);
    assert_eq!(ids.len(), 1);
}

#[test]
fn test_amount_equal_max_succeeds() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 100, 1_000);
    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![&env, make_payment(&env, 1_000, "at-max")];
    let ids = client.create_batch(&merchant, &req(&env, 11), &payments);
    assert_eq!(ids.len(), 1);
}

#[test]
#[should_panic(expected = "outside configured limits")]
fn test_amount_max_plus_1_reverts() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 100, 1_000);
    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![&env, make_payment(&env, 1_001, "above-max")];
    client.create_batch(&merchant, &req(&env, 12), &payments);
}

#[test]
fn test_admin_can_update_limits_without_redeploy() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 100, 1_000);

    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![&env, make_payment(&env, 5_000, "above-old-max")];
    // Above the original max, so this must revert before the limit update.
    let result = client.try_create_batch(&merchant, &payments);
    assert!(result.is_err());

    client.set_limits(&10, &10_000);
    let ids = client.create_batch(&merchant, &req(&env, 14), &payments);
    assert_eq!(ids.len(), 1);
}

#[test]
fn test_get_admin_returns_initialized_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin) = deploy_and_init(&env, 1, 10_000);

    assert_eq!(client.get_admin(), admin);
}

#[test]
fn test_transfer_admin_updates_admin_and_emits_event() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin) = deploy_and_init(&env, 1, 10_000);

    let new_admin = Address::generate(&env);
    client.transfer_admin(&admin, &new_admin);

    let events = env.events().all();
    assert_eq!(events.len(), 1);
    assert_eq!(client.get_admin(), new_admin);
}

#[test]
fn test_new_admin_can_set_limits_after_transfer() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin) = deploy_and_init(&env, 100, 1_000);

    let new_admin = Address::generate(&env);
    client.transfer_admin(&admin, &new_admin);
    assert_eq!(client.get_admin(), new_admin);

    client.set_limits(&10, &10_000);

    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![&env, make_payment(&env, 5_000, "above-old-max")];
    let ids = client.create_batch(&merchant, &req(&env, 15), &payments);
    assert_eq!(ids.len(), 1);
}

#[test]
#[should_panic(expected = "cannot transfer to self")]
fn test_transfer_admin_to_self_reverts() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin) = deploy_and_init(&env, 1, 10_000);

    client.transfer_admin(&admin, &admin);
}

// --- Issue #376: merchant-scoped request identity / idempotency ---

#[test]
fn test_identical_request_returns_original_ids_and_no_new_state() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);
    let merchant = Address::generate(&env);
    let payments = soroban_sdk::vec![
        &env,
        make_payment(&env, 100, "order-a"),
        make_payment(&env, 200, "order-b"),
    ];
    let request_id = req(&env, 77);

    let first = client.create_batch(&merchant, &request_id, &payments);
    let count_after_first = client.get_payment_count();
    let events_after_first = env.events().all().len();

    let second = client.create_batch(&merchant, &request_id, &payments);
    assert_eq!(second, first);
    assert_eq!(client.get_payment_count(), count_after_first);
    assert_eq!(env.events().all().len(), events_after_first);
}

#[test]
#[should_panic(expected = "batch request id conflict: payload mismatch")]
fn test_same_request_id_with_changed_items_conflicts() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);
    let merchant = Address::generate(&env);
    let request_id = req(&env, 88);

    let original = soroban_sdk::vec![&env, make_payment(&env, 100, "order-a")];
    client.create_batch(&merchant, &request_id, &original);

    let changed = soroban_sdk::vec![&env, make_payment(&env, 101, "order-a")];
    client.create_batch(&merchant, &request_id, &changed);
}

#[test]
fn test_same_request_id_different_merchants_isolated() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);
    let merchant_a = Address::generate(&env);
    let merchant_b = Address::generate(&env);
    let request_id = req(&env, 99);
    let payments = soroban_sdk::vec![&env, make_payment(&env, 100, "same")];

    let ids_a = client.create_batch(&merchant_a, &request_id, &payments);
    let ids_b = client.create_batch(&merchant_b, &request_id, &payments);
    // Both succeed (scoped per merchant); IDs differ because merchant is in seed.
    assert_eq!(ids_a.len(), 1);
    assert_eq!(ids_b.len(), 1);
    assert_ne!(ids_a.get(0).unwrap(), ids_b.get(0).unwrap());
}

// --- Issue #377: aggregate batch total cap ---

#[test]
fn test_batch_at_aggregate_limit_commits() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);
    let merchant = Address::generate(&env);

    client.set_max_batch_total(&Some(1_500));
    assert_eq!(client.get_max_batch_total(), Some(1_500));

    let payments = soroban_sdk::vec![
        &env,
        make_payment(&env, 500, "a"),
        make_payment(&env, 500, "b"),
        make_payment(&env, 500, "c"),
    ];
    let ids = client.create_batch(&merchant, &req(&env, 120), &payments);
    assert_eq!(ids.len(), 3);
    assert_eq!(client.get_payment_count(), 3);
}

#[test]
#[should_panic(expected = "batch total exceeds configured aggregate limit")]
fn test_batch_above_aggregate_limit_reverts() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);
    let merchant = Address::generate(&env);

    client.set_max_batch_total(&Some(1_000));
    let payments = soroban_sdk::vec![
        &env,
        make_payment(&env, 400, "a"),
        make_payment(&env, 400, "b"),
        make_payment(&env, 201, "c"), // total 1001, each item individually valid
    ];
    client.create_batch(&merchant, &req(&env, 121), &payments);
}

#[test]
fn test_batch_above_aggregate_limit_leaves_counter_and_events_unchanged() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 10_000);
    let merchant = Address::generate(&env);

    // Commit a valid batch first to establish baseline.
    let ok = soroban_sdk::vec![&env, make_payment(&env, 100, "ok")];
    client.create_batch(&merchant, &req(&env, 130), &ok);
    let count_before = client.get_payment_count();
    let events_before = env.events().all().len();

    client.set_max_batch_total(&Some(500));
    let too_much = soroban_sdk::vec![
        &env,
        make_payment(&env, 300, "x"),
        make_payment(&env, 300, "y"), // total 600 > 500, items individually valid
    ];
    let res = client.try_create_batch(&merchant, &req(&env, 131), &too_much);
    assert!(res.is_err());
    assert_eq!(client.get_payment_count(), count_before);
    assert_eq!(env.events().all().len(), events_before);
}

// --- Issue #427: resource budget envelope at MAX_BATCH_CEILING (100) ---

#[contract]
pub struct MockMerchantRegistry;

#[contractimpl]
impl MockMerchantRegistry {
    pub fn approve(env: Env, merchant: Address) {
        env.storage().persistent().set(&merchant, &true);
    }

    pub fn is_approved(env: Env, merchant: Address) -> bool {
        env.storage().persistent().get(&merchant).unwrap_or(false)
    }
}

// Documented Soroban deployment budget ceilings for a single MAX_BATCH_CEILING (100)
// `create_batch` invocation (well within Stellar protocol per-tx limits of
// 100M CPU instructions and 40 MiB memory).
const DEPLOY_BUDGET_CPU_INSTRUCTIONS: u64 = 50_000_000;
const DEPLOY_BUDGET_MEM_BYTES: u64 = 16_000_000;
const DEPLOY_BUDGET_WRITE_ENTRIES: u32 = 120;
const DEPLOY_BUDGET_READ_BYTES: u32 = 64_000;
const DEPLOY_BUDGET_WRITE_BYTES: u32 = 64_000;

fn build_ceiling_batch(env: &Env) -> Vec<PaymentInput> {
    let customer = Address::generate(env);
    let mut payments = soroban_sdk::vec![env];
    for i in 0..MAX_BATCH_CEILING {
        payments.push_back(PaymentInput {
            amount: (i as i128 + 1) * 100,
            memo: String::from_str(env, "settlement-batch-item-ref"),
            customer: if i % 2 == 0 {
                Some(customer.clone())
            } else {
                None
            },
        });
    }
    payments
}

fn assert_and_report_ceiling_budget(env: &Env, label: &str) {
    extern crate std;
    let cpu = env.cost_estimate().budget().cpu_instruction_cost();
    let mem = env.cost_estimate().budget().memory_bytes_cost();
    let res = env.cost_estimate().resources();

    std::println!(
        "[batch_payments ceiling={} ({})] cpu={} mem={}B read_entries={} write_entries={} read_bytes={}B write_bytes={}B",
        MAX_BATCH_CEILING,
        label,
        cpu,
        mem,
        res.read_entries,
        res.write_entries,
        res.read_bytes,
        res.write_bytes,
    );

    assert!(
        cpu <= DEPLOY_BUDGET_CPU_INSTRUCTIONS,
        "{}: CPU {} exceeded deployment budget {}",
        label,
        cpu,
        DEPLOY_BUDGET_CPU_INSTRUCTIONS
    );
    assert!(
        mem <= DEPLOY_BUDGET_MEM_BYTES,
        "{}: memory {}B exceeded deployment budget {}B",
        label,
        mem,
        DEPLOY_BUDGET_MEM_BYTES
    );
    assert!(
        res.write_entries <= DEPLOY_BUDGET_WRITE_ENTRIES,
        "{}: write_entries {} exceeded deployment budget {}",
        label,
        res.write_entries,
        DEPLOY_BUDGET_WRITE_ENTRIES
    );
    assert!(
        res.read_bytes <= DEPLOY_BUDGET_READ_BYTES,
        "{}: read_bytes {}B exceeded deployment budget {}B",
        label,
        res.read_bytes,
        DEPLOY_BUDGET_READ_BYTES
    );
    assert!(
        res.write_bytes <= DEPLOY_BUDGET_WRITE_BYTES,
        "{}: write_bytes {}B exceeded deployment budget {}B",
        label,
        res.write_bytes,
        DEPLOY_BUDGET_WRITE_BYTES
    );
}

#[test]
fn test_budget_at_max_batch_ceiling_without_registry() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 100_000);
    client.set_max_batch_size(&MAX_BATCH_CEILING);
    client.set_max_batch_total(&Some(1_000_000));

    let merchant = Address::generate(&env);
    let payments = build_ceiling_batch(&env);
    let request_id = req(&env, 200);

    env.cost_estimate().budget().reset_default();
    let ids = client.create_batch(&merchant, &request_id, &payments);
    assert_eq!(ids.len(), MAX_BATCH_CEILING);

    assert_and_report_ceiling_budget(&env, "without_registry");
}

#[test]
fn test_budget_at_max_batch_ceiling_with_registry() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin) = deploy_and_init(&env, 1, 100_000);
    client.set_max_batch_size(&MAX_BATCH_CEILING);
    client.set_max_batch_total(&Some(1_000_000));

    let registry_id = env.register(MockMerchantRegistry, ());
    let registry_client = MockMerchantRegistryClient::new(&env, &registry_id);
    let merchant = Address::generate(&env);
    registry_client.approve(&merchant);
    client.set_registry(&Some(registry_id));

    let payments = build_ceiling_batch(&env);
    let request_id = req(&env, 201);

    env.cost_estimate().budget().reset_default();
    let ids = client.create_batch(&merchant, &request_id, &payments);
    assert_eq!(ids.len(), MAX_BATCH_CEILING);

    assert_and_report_ceiling_budget(&env, "with_registry");
}
