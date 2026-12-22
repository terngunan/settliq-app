#![cfg(test)]

use soroban_sdk::{
    testutils::{Address as _, Events, Ledger},
    vec,
    xdr::ToXdr,
    Address, BytesN, Env, String,
};

use crate::{
    AdminTransferredEvent, DataKey, SettlementAsset, SettlementLedgerContract,
    SettlementLedgerContractClient, SettlementRecord, SettlementRecordedEvent,
    SettlementVoidedEvent, DEFAULT_ASSET_CODE, DEFAULT_ASSET_DECIMALS, SCHEMA_VERSION_CANONICAL,
    SCHEMA_VERSION_EXPLICIT_ASSET,
};

fn pid(env: &Env, seed: u8) -> BytesN<32> {
    BytesN::from_array(env, &[seed; 32])
}

fn fiat_ref(env: &Env, s: &str) -> String {
    String::from_str(env, s)
}

fn setup() -> (Env, Address, SettlementLedgerContractClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_700_000_001);
    let admin = Address::generate(&env);
    let id = env.register(SettlementLedgerContract, (&admin,));
    let client = SettlementLedgerContractClient::new(&env, &id);
    (env, admin, client)
}

fn record(
    client: &SettlementLedgerContractClient,
    admin: &Address,
    env: &Env,
    seed: u8,
    merchant: &Address,
    amount: i128,
    fee: i128,
) {
    client.record_settlement(
        admin,
        &pid(env, seed),
        merchant,
        &amount,
        &fee,
        &(amount - fee),
        &1_700_000_000u64,
        &fiat_ref(env, "REF-001"),
    );
}

// ── basic record + get ────────────────────────────────────────────────────────

#[test]
fn test_record_and_get() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);

    client.record_settlement(
        &admin,
        &pid(&env, 1),
        &merchant,
        &10_000,
        &200,
        &9_800,
        &1_700_000_000u64,
        &fiat_ref(&env, "TXN-ABC"),
    );

    let r = client.get_settlement(&pid(&env, 1));
    assert_eq!(r.amount, 10_000);
    assert_eq!(r.fee, 200);
    assert_eq!(r.net, 9_800);
    assert_eq!(r.timestamp, 1_700_000_000u64);
}

// ── fiat_ref length validation ────────────────────────────────────────────────

#[test]
#[should_panic(expected = "fiat_ref must not be empty")]
fn test_record_settlement_empty_fiat_ref_panics() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);

    client.record_settlement(
        &admin,
        &pid(&env, 60),
        &merchant,
        &1_000,
        &20,
        &980,
        &1_700_000_000u64,
        &fiat_ref(&env, ""),
    );
}

#[test]
fn test_record_settlement_max_length_fiat_ref_succeeds() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    let max_ref = "a".repeat(128);

    client.record_settlement(
        &admin,
        &pid(&env, 61),
        &merchant,
        &1_000,
        &20,
        &980,
        &1_700_000_000u64,
        &fiat_ref(&env, &max_ref),
    );

    assert_eq!(client.get_settlement(&pid(&env, 61)).fiat_ref.len(), 128);
}

#[test]
#[should_panic(expected = "fiat_ref exceeds maximum length")]
fn test_record_settlement_over_limit_fiat_ref_panics() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    let too_long = "a".repeat(129);

    client.record_settlement(
        &admin,
        &pid(&env, 62),
        &merchant,
        &1_000,
        &20,
        &980,
        &1_700_000_000u64,
        &fiat_ref(&env, &too_long),
    );
}

// ── administration ──────────────────────────────────────────────────────────

#[test]
fn test_get_admin_returns_deployment_admin() {
    let (env, admin, client) = setup();
    env.set_auths(&[]);

    assert_eq!(client.get_admin(), admin);
}

#[test]
fn test_get_admin_returns_rotated_admin() {
    let (env, admin, client) = setup();
    let new_admin = Address::generate(&env);
    client.transfer_admin(&admin, &new_admin);
    env.set_auths(&[]);

    assert_eq!(client.get_admin(), new_admin);
}

#[test]
fn test_admin_rotation_allows_new_admin_to_record() {
    let (env, admin, client) = setup();
    let new_admin = Address::generate(&env);
    let merchant = Address::generate(&env);

    client.transfer_admin(&admin, &new_admin);
    record(&client, &new_admin, &env, 5, &merchant, 10_000, 200);

    assert_eq!(client.get_merchant_settlement_count(&merchant), 1);
}

#[test]
fn test_transfer_admin_emits_event() {
    let (env, admin, client) = setup();
    let new_admin = Address::generate(&env);

    client.transfer_admin(&admin, &new_admin);

    let expected = AdminTransferredEvent {
        old_admin: admin.clone(),
        new_admin: new_admin.clone(),
    };

    let expected_topics = vec![
        &env,
        String::from_str(&env, "SETTLEMENT_LEDGER"),
        String::from_str(&env, "admin_transferred"),
    ]
    .to_xdr(&env);
    let expected_data = expected.to_xdr(&env);
    let events = env.events().all();
    let found = events.iter().any(|(contract, topics, data)| {
        contract == client.address
            && topics.to_xdr(&env) == expected_topics
            && data.to_xdr(&env) == expected_data
    });
    assert!(found, "AdminTransferredEvent not emitted");
}

// ── immutability: duplicate write must panic ──────────────────────────────────

#[test]
fn test_duplicate_record_panics() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    record(&client, &admin, &env, 2, &merchant, 5_000, 100);

    let result = client.try_record_settlement(
        &admin,
        &pid(&env, 2),
        &merchant,
        &5_000,
        &100,
        &4_900,
        &1_700_000_001u64,
        &fiat_ref(&env, "DUP"),
    );
    assert!(result.is_err());
}

#[test]
#[should_panic(expected = "caller is not admin")]
fn test_record_settlement_unauthorized_caller_panics() {
    let (env, _admin, client) = setup();
    let caller = Address::generate(&env);
    let merchant = Address::generate(&env);
    record(&client, &caller, &env, 8, &merchant, 1_000, 20);
}

#[test]
fn test_void_preserves_original_settlement() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    record(&client, &admin, &env, 7, &merchant, 1_000, 20);
    client.void_settlement(
        &admin,
        &pid(&env, 7),
        &fiat_ref(&env, "operator correction"),
    );
    assert_eq!(client.get_settlement(&pid(&env, 7)).amount, 1_000);
    assert_eq!(
        client.get_void(&pid(&env, 7)).unwrap().reason,
        fiat_ref(&env, "operator correction")
    );
}

#[test]
fn test_void_settlement_emits_event() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    record(&client, &admin, &env, 9, &merchant, 1_000, 20);

    let reason = fiat_ref(&env, "operator correction");
    client.void_settlement(&admin, &pid(&env, 9), &reason);

    let voided_at = env.ledger().timestamp();
    let expected = SettlementVoidedEvent {
        payment_id: pid(&env, 9),
        reason: reason.clone(),
        voided_at,
    };

    let expected_topics = vec![
        &env,
        String::from_str(&env, "SETTLEMENT_LEDGER"),
        String::from_str(&env, "settlement_voided"),
    ]
    .to_xdr(&env);
    let expected_data = expected.to_xdr(&env);
    let events = env.events().all();
    let found = events.iter().any(|(contract, topics, data)| {
        contract == client.address
            && topics.to_xdr(&env) == expected_topics
            && data.to_xdr(&env) == expected_data
    });
    assert!(found, "SettlementVoidedEvent not emitted");
}

// ── fee + net must equal amount ───────────────────────────────────────────────

#[test]
fn test_invariant_fee_plus_net_equals_amount() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);

    let result = client.try_record_settlement(
        &admin,
        &pid(&env, 3),
        &merchant,
        &10_000,
        &300,
        &9_500, // wrong: 300 + 9500 != 10000
        &1_700_000_000u64,
        &fiat_ref(&env, "BAD"),
    );
    assert!(result.is_err());
}

// ── zero fee (fee-free merchant) ──────────────────────────────────────────────

#[test]
fn test_zero_fee() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);

    client.record_settlement(
        &admin,
        &pid(&env, 4),
        &merchant,
        &8_000,
        &0,
        &8_000,
        &1_700_000_000u64,
        &fiat_ref(&env, "FREE"),
    );

    let r = client.get_settlement(&pid(&env, 4));
    assert_eq!(r.fee, 0);
    assert_eq!(r.net, 8_000);
}

// ── pagination ────────────────────────────────────────────────────────────────

#[test]
fn test_list_settlements_pagination() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);

    // Record 25 settlements for the same merchant (seeds 10..34)
    for seed in 10u8..35 {
        record(&client, &admin, &env, seed, &merchant, 1_000, 20);
    }

    assert_eq!(client.get_merchant_settlement_count(&merchant), 25);

    let page0 = client.get_merchant_settlement_page(&merchant, &0);
    assert_eq!(page0.len(), 20); // full page

    let page1 = client.get_merchant_settlement_page(&merchant, &1);
    assert_eq!(page1.len(), 5); // remainder

    let page2 = client.get_merchant_settlement_page(&merchant, &2);
    assert_eq!(page2.len(), 0); // beyond end
}

// ── different merchants are isolated ─────────────────────────────────────────

#[test]
fn test_merchant_isolation() {
    let (env, admin, client) = setup();
    let m1 = Address::generate(&env);
    let m2 = Address::generate(&env);

    record(&client, &admin, &env, 50, &m1, 2_000, 40);
    record(&client, &admin, &env, 51, &m1, 2_000, 40);
    record(&client, &admin, &env, 52, &m2, 3_000, 60);

    assert_eq!(client.get_merchant_settlement_count(&m1), 2);
    assert_eq!(client.get_merchant_settlement_count(&m2), 1);
}

// ── settlement asset convention (issue #432) ─────────────────────────────────

#[test]
fn test_default_asset_convention() {
    let (env, _admin, client) = setup();
    let default_asset = client.get_default_asset();
    assert_eq!(
        default_asset.code,
        String::from_str(&env, DEFAULT_ASSET_CODE)
    );
    assert_eq!(default_asset.decimals, DEFAULT_ASSET_DECIMALS);
    assert_eq!(default_asset.code, String::from_str(&env, "USDC"));
    assert_eq!(default_asset.decimals, 7);
}

#[test]
fn test_legacy_record_remains_readable_with_canonical_asset() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);

    // 1. Record via canonical v1 entrypoint (10.0000000 USDC = 100_000_000 stroops)
    let id_v1 = pid(&env, 70);
    client.record_settlement(
        &admin,
        &id_v1,
        &merchant,
        &100_000_000,
        &1_000_000,
        &99_000_000,
        &1_700_000_000u64,
        &fiat_ref(&env, "V1-CANONICAL"),
    );

    let asset = client.get_settlement_asset(&id_v1);
    assert_eq!(
        asset,
        SettlementAsset {
            code: String::from_str(&env, "USDC"),
            decimals: 7,
        }
    );

    let view = client.get_settlement_with_asset(&id_v1);
    assert_eq!(view.schema_version, SCHEMA_VERSION_CANONICAL);
    assert_eq!(view.asset, asset);
    assert_eq!(view.record.amount, 100_000_000);
    assert_eq!(view.record.fee, 1_000_000);
    assert_eq!(view.record.net, 99_000_000);

    // 2. Simulate a pre-existing stored v1 SettlementRecord without any SettlementAsset key
    let legacy_id = pid(&env, 71);
    let legacy_record = SettlementRecord {
        payment_id: legacy_id.clone(),
        merchant: merchant.clone(),
        amount: 50_000_000,
        fee: 500_000,
        net: 49_500_000,
        timestamp: 1_699_999_000u64,
        fiat_ref: fiat_ref(&env, "LEGACY-STORED"),
    };
    env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .set(&DataKey::Settlement(legacy_id.clone()), &legacy_record);
    });

    let read_legacy = client.get_settlement(&legacy_id);
    assert_eq!(read_legacy.amount, 50_000_000);
    let legacy_view = client.get_settlement_with_asset(&legacy_id);
    assert_eq!(legacy_view.schema_version, SCHEMA_VERSION_CANONICAL);
    assert_eq!(legacy_view.asset.code, String::from_str(&env, "USDC"));
    assert_eq!(legacy_view.asset.decimals, 7);
    assert_eq!(legacy_view.record.net, 49_500_000);
}

#[test]
fn test_record_settlement_with_explicit_asset() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    let id = pid(&env, 72);

    client.record_settlement_with_asset(
        &admin,
        &id,
        &merchant,
        &250_000, // 2,500.00 USD in cents (2 decimals)
        &5_000,
        &245_000,
        &1_700_000_000u64,
        &fiat_ref(&env, "USD-WIRE-001"),
        &String::from_str(&env, "USD"),
        &2u32,
    );

    let view = client.get_settlement_with_asset(&id);
    assert_eq!(view.schema_version, SCHEMA_VERSION_EXPLICIT_ASSET);
    assert_eq!(view.asset.code, String::from_str(&env, "USD"));
    assert_eq!(view.asset.decimals, 2);
    assert_eq!(view.record.amount, 250_000);
    assert_eq!(view.record.fee, 5_000);
    assert_eq!(view.record.net, 245_000);

    assert_eq!(client.get_settlement_asset(&id), view.asset);
    assert_eq!(
        client.get_settlement(&id).fiat_ref,
        fiat_ref(&env, "USD-WIRE-001")
    );
}

#[test]
#[should_panic(expected = "asset_code must not be empty")]
fn test_record_settlement_with_empty_asset_code_panics() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    client.record_settlement_with_asset(
        &admin,
        &pid(&env, 73),
        &merchant,
        &1_000,
        &20,
        &980,
        &1_700_000_000u64,
        &fiat_ref(&env, "REF-EMPTY-ASSET"),
        &String::from_str(&env, ""),
        &7u32,
    );
}

#[test]
#[should_panic(expected = "decimals exceeds maximum supported precision")]
fn test_record_settlement_with_excessive_decimals_panics() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    client.record_settlement_with_asset(
        &admin,
        &pid(&env, 74),
        &merchant,
        &1_000,
        &20,
        &980,
        &1_700_000_000u64,
        &fiat_ref(&env, "REF-BAD-DECIMALS"),
        &String::from_str(&env, "USDC"),
        &19u32,
    );
}

// ── overflow handling in amount validation (#408) ────────────────────────────

#[test]
fn test_near_limit_valid_sum_records_correctly() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    let id = pid(&env, 80);

    let amount = i128::MAX;
    let fee = 1_000i128;
    let net = i128::MAX - fee;

    client.record_settlement(
        &admin,
        &id,
        &merchant,
        &amount,
        &fee,
        &net,
        &1_700_000_000u64,
        &fiat_ref(&env, "NEAR-LIMIT-OK"),
    );

    let r = client.get_settlement(&id);
    assert_eq!(r.amount, amount);
    assert_eq!(r.fee, fee);
    assert_eq!(r.net, net);
    assert_eq!(client.get_total_settlement_count(), 1);
    assert_eq!(client.get_merchant_settlement_count(&merchant), 1);
}

#[test]
fn test_overflowing_invalid_sum_leaves_counts_and_records_unchanged() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);

    let bad_id_1 = pid(&env, 81);
    let res1 = client.try_record_settlement(
        &admin,
        &bad_id_1,
        &merchant,
        &100,
        &i128::MAX,
        &1,
        &1_700_000_000u64,
        &fiat_ref(&env, "OVERFLOW-1"),
    );
    assert!(res1.is_err());

    let bad_id_2 = pid(&env, 82);
    let half_plus_one = (i128::MAX / 2) + 1;
    let res2 = client.try_record_settlement(
        &admin,
        &bad_id_2,
        &merchant,
        &1_000,
        &half_plus_one,
        &half_plus_one,
        &1_700_000_000u64,
        &fiat_ref(&env, "OVERFLOW-2"),
    );
    assert!(res2.is_err());

    assert_eq!(client.get_total_settlement_count(), 0);
    assert_eq!(client.get_merchant_settlement_count(&merchant), 0);
    assert!(client.try_get_settlement(&bad_id_1).is_err());
    assert!(client.try_get_settlement(&bad_id_2).is_err());
}

// ── business settlement time in recorded event (#409) ────────────────────────

#[test]
fn test_settlement_recorded_event_carries_same_ledger_timestamp() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    let id = pid(&env, 83);
    let ledger_time = env.ledger().timestamp();

    client.record_settlement(
        &admin,
        &id,
        &merchant,
        &10_000,
        &250,
        &9_750,
        &ledger_time,
        &fiat_ref(&env, "SAME-LEDGER-TIME"),
    );

    let expected = SettlementRecordedEvent {
        payment_id: id,
        merchant,
        amount: 10_000,
        fee: 250,
        net: 9_750,
        fiat_ref: fiat_ref(&env, "SAME-LEDGER-TIME"),
        timestamp: ledger_time,
    };

    let expected_topics = vec![
        &env,
        String::from_str(&env, "SETTLEMENT_LEDGER"),
        String::from_str(&env, "settlement_recorded"),
    ]
    .to_xdr(&env);
    let expected_data = expected.to_xdr(&env);
    let events = env.events().all();
    let found = events.iter().any(|(contract, topics, data)| {
        contract == client.address
            && topics.to_xdr(&env) == expected_topics
            && data.to_xdr(&env) == expected_data
    });
    assert!(
        found,
        "SettlementRecordedEvent with same-ledger timestamp not emitted"
    );
}

#[test]
fn test_settlement_recorded_event_carries_backdated_business_timestamp() {
    let (env, admin, client) = setup();
    let merchant = Address::generate(&env);
    let id = pid(&env, 84);
    let ledger_time = env.ledger().timestamp();
    let backdated_time = ledger_time - 86_400; // 1 day earlier

    client.record_settlement(
        &admin,
        &id,
        &merchant,
        &20_000,
        &500,
        &19_500,
        &backdated_time,
        &fiat_ref(&env, "BACKDATED-TIME"),
    );

    let expected = SettlementRecordedEvent {
        payment_id: id,
        merchant,
        amount: 20_000,
        fee: 500,
        net: 19_500,
        fiat_ref: fiat_ref(&env, "BACKDATED-TIME"),
        timestamp: backdated_time,
    };

    let expected_topics = vec![
        &env,
        String::from_str(&env, "SETTLEMENT_LEDGER"),
        String::from_str(&env, "settlement_recorded"),
    ]
    .to_xdr(&env);
    let expected_data = expected.to_xdr(&env);
    let events = env.events().all();
    let found = events.iter().any(|(contract, topics, data)| {
        contract == client.address
            && topics.to_xdr(&env) == expected_topics
            && data.to_xdr(&env) == expected_data
    });
    assert!(
        found,
        "SettlementRecordedEvent with backdated timestamp not emitted"
    );
    assert_ne!(backdated_time, ledger_time);
}
