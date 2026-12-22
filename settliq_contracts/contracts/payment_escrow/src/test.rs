#![cfg(test)]

use crate::{
    AssetType, DataKey, DepositEvent, PaymentEscrowContract, PaymentEscrowContractClient,
    PaymentStatus,
};
use merchant_registry::{MerchantRegistryContract, MerchantRegistryContractClient};
use soroban_sdk::{
    testutils::{storage::Persistent as _, Address as _, Ledger},
    token, Address, BytesN, Env, String,
};

const DEFAULT_PAYMENT_TTL: u32 = 100;
const EMERGENCY_COOLDOWN_LEDGERS: u32 = 50;

type Setup = (
    Env,
    PaymentEscrowContractClient<'static>,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
);

fn deploy_escrow(
    env: &Env,
    admin: &Address,
    xlm: &Address,
    usdc: &Address,
    registry: Option<Address>,
    emergency_signers: &soroban_sdk::Vec<Address>,
    emergency_treasury: &Address,
) -> Address {
    env.register(
        PaymentEscrowContract,
        (
            admin,
            xlm,
            usdc,
            &DEFAULT_PAYMENT_TTL,
            &registry,
            emergency_signers.clone(),
            emergency_treasury,
            &EMERGENCY_COOLDOWN_LEDGERS,
        ),
    )
}

fn setup_env() -> Setup {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_sequence_number(10);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token_admin = Address::generate(&env);

    let usdc = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();
    let xlm = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();

    let emergency_signer_one = Address::generate(&env);
    let emergency_signer_two = Address::generate(&env);
    let emergency_signer_three = Address::generate(&env);
    let emergency_treasury = Address::generate(&env);
    let emergency_signers = soroban_sdk::vec![
        &env,
        emergency_signer_one.clone(),
        emergency_signer_two.clone(),
        emergency_signer_three.clone(),
    ];

    let contract_id = deploy_escrow(
        &env,
        &admin,
        &xlm,
        &usdc,
        None,
        &emergency_signers,
        &emergency_treasury,
    );
    let client = PaymentEscrowContractClient::new(&env, &contract_id);

    token::StellarAssetClient::new(&env, &usdc).mint(&customer, &1_000_000_000i128);

    (
        env,
        client,
        contract_id,
        admin,
        customer,
        merchant,
        usdc,
        xlm,
        emergency_signer_one,
        emergency_signer_two,
        emergency_signer_three,
        emergency_treasury,
    )
}

fn setup_with_registry() -> (
    Env,
    PaymentEscrowContractClient<'static>,
    MerchantRegistryContractClient<'static>,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
    Address,
) {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_sequence_number(10);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token_admin = Address::generate(&env);

    let usdc = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();
    let xlm = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();

    let emergency_signer_one = Address::generate(&env);
    let emergency_signer_two = Address::generate(&env);
    let emergency_signer_three = Address::generate(&env);
    let emergency_treasury = Address::generate(&env);
    let emergency_signers = soroban_sdk::vec![
        &env,
        emergency_signer_one.clone(),
        emergency_signer_two.clone(),
        emergency_signer_three.clone(),
    ];

    let registry_id = env.register(MerchantRegistryContract, (&admin,));
    let registry = MerchantRegistryContractClient::new(&env, &registry_id);
    registry.register_merchant(&merchant, &String::from_str(&env, "Merchant"));

    let escrow_id = deploy_escrow(
        &env,
        &admin,
        &xlm,
        &usdc,
        Some(registry_id.clone()),
        &emergency_signers,
        &emergency_treasury,
    );
    let escrow = PaymentEscrowContractClient::new(&env, &escrow_id);

    token::StellarAssetClient::new(&env, &usdc).mint(&customer, &1_000_000_000i128);

    (
        env,
        escrow,
        registry,
        admin,
        customer,
        merchant,
        usdc,
        emergency_signer_one,
        emergency_signer_two,
        emergency_signer_three,
        emergency_treasury,
    )
}

fn make_id(env: &Env, seed: u8) -> BytesN<32> {
    BytesN::from_array(env, &[seed; 32])
}

fn deposit_default_ttl(
    client: &PaymentEscrowContractClient<'_>,
    customer: &Address,
    payment_id: &BytesN<32>,
    merchant: &Address,
    amount: i128,
) {
    client.deposit(
        customer,
        payment_id,
        merchant,
        &amount,
        &DEFAULT_PAYMENT_TTL,
        &AssetType::Usdc,
    );
}

#[test]
fn test_constructor() {
    let (env, client, _contract_id, admin, _customer, _merchant, usdc, xlm, ..) = setup_env();

    assert_eq!(client.get_admin(), admin);
    assert_eq!(client.get_usdc_token(), usdc);
    assert_eq!(client.get_xlm_token(), xlm);
    assert_eq!(client.get_default_ttl_ledgers(), DEFAULT_PAYMENT_TTL);
    assert_eq!(client.get_version(), 1);
    assert_eq!(client.get_registry(), None);
}

#[test]
fn test_deposit_happy_path() {
    let (env, client, contract_id, _admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    client.deposit(
        &customer,
        &payment_id,
        &merchant,
        &250_000_000i128,
        &DEFAULT_PAYMENT_TTL,
        &AssetType::Usdc,
    );

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.amount, 250_000_000);
    assert_eq!(payment.released_amount, 0);
    assert_eq!(payment.customer, customer);
    assert_eq!(payment.merchant, merchant);
    assert_eq!(payment.status, PaymentStatus::Pending);
    assert_eq!(payment.expiry, 110);
    assert_eq!(payment.dispute_window_end, 110);
    assert_eq!(payment.dispute_reason, None);
    assert_eq!(payment.asset_type, AssetType::Usdc);
    assert_eq!(client.get_balance(&payment_id), 250_000_000);
    assert_eq!(client.get_expiry(&payment_id), 110);

    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&customer), 750_000_000);
    assert_eq!(token_client.balance(&contract_id), 250_000_000);
}

#[test]
#[should_panic(expected = "Payment ID already exists")]
fn test_deposit_duplicate_payment_id() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
}

#[test]
#[should_panic(expected = "Amount must be > 0")]
fn test_deposit_zero_amount() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    client.deposit(
        &customer,
        &make_id(&env, 1),
        &merchant,
        &0i128,
        &DEFAULT_PAYMENT_TTL,
        &AssetType::Usdc,
    );
}

#[test]
#[should_panic(expected = "TTL must be > 0")]
fn test_deposit_zero_ttl() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    client.deposit(
        &customer,
        &make_id(&env, 1),
        &merchant,
        &250_000_000i128,
        &0u32,
        &AssetType::Usdc,
    );
}

#[test]
#[should_panic(expected = "TTL exceeds maximum")]
fn test_deposit_excessive_ttl() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    let ttl = client.get_max_ttl_ledgers() + 1;
    client.deposit(
        &customer,
        &make_id(&env, 1),
        &merchant,
        &250_000_000i128,
        &ttl,
        &AssetType::Usdc,
    );
}

#[test]
fn test_release_happy_path() {
    let (env, client, contract_id, admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.release(&admin, &payment_id);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Released);
    assert_eq!(payment.released_amount, 250_000_000);
    assert_eq!(client.get_balance(&payment_id), 0);

    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&merchant), 250_000_000);
    assert_eq!(token_client.balance(&contract_id), 0);
}

#[test]
fn test_partial_release_multiple_steps() {
    let (env, client, contract_id, admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.release_partial(&admin, &payment_id, &100_000_000i128);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Pending);
    assert_eq!(payment.released_amount, 100_000_000);
    assert_eq!(client.get_balance(&payment_id), 150_000_000);

    client.release_partial(&admin, &payment_id, &150_000_000i128);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Released);
    assert_eq!(payment.released_amount, 250_000_000);

    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&merchant), 250_000_000);
    assert_eq!(token_client.balance(&contract_id), 0);
}

#[test]
#[should_panic(expected = "Release amount exceeds remaining balance")]
fn test_partial_release_prevents_over_release() {
    let (env, client, _contract_id, admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.release_partial(&admin, &payment_id, &200_000_000i128);
    client.release_partial(&admin, &payment_id, &100_000_000i128);
}

#[test]
#[should_panic(expected = "Release amount must be > 0")]
fn test_partial_release_zero_amount() {
    let (env, client, _contract_id, admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.release_partial(&admin, &payment_id, &0i128);
}

#[test]
#[should_panic(expected = "Payment fully released")]
fn test_partial_release_fully_released_payment() {
    let (env, client, _contract_id, admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.release(&admin, &payment_id);
    client.release_partial(&admin, &payment_id, &1i128);
}

#[test]
fn test_refund_returns_remaining_balance_after_partial_release() {
    let (env, client, contract_id, admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.release_partial(&admin, &payment_id, &100_000_000i128);
    env.ledger().set_sequence_number(111);
    client.refund(&admin, &payment_id);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Expired);
    assert_eq!(client.get_balance(&payment_id), 0);

    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&merchant), 100_000_000);
    assert_eq!(token_client.balance(&customer), 900_000_000);
    assert_eq!(token_client.balance(&contract_id), 0);
}

#[test]
fn test_expire_refunds_customer() {
    let (env, client, contract_id, _admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    env.ledger().set_sequence_number(111);
    client.expire(&payment_id);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Expired);
    assert_eq!(client.get_balance(&payment_id), 0);

    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&customer), 1_000_000_000);
    assert_eq!(token_client.balance(&contract_id), 0);
}

#[test]
#[should_panic(expected = "Payment has not expired")]
fn test_expire_before_ttl() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.expire(&payment_id);
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_release_unauthorized() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);
    let random = Address::generate(&env);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.release(&random, &payment_id);
}

#[test]
#[should_panic(expected = "Payment not found")]
fn test_release_invalid_payment_id() {
    let (env, client, _contract_id, admin, _customer, _merchant, _usdc, ..) = setup_env();
    client.release(&admin, &make_id(&env, 99));
}

#[test]
#[should_panic(expected = "Payment expired")]
fn test_release_expired_payment() {
    let (env, client, _contract_id, admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    env.ledger().set_sequence_number(111);
    client.release(&admin, &payment_id);
}

#[test]
#[should_panic(expected = "Payment fully released")]
fn test_release_already_settled_payment() {
    let (env, client, _contract_id, admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.release(&admin, &payment_id);
    client.release(&admin, &payment_id);
}

#[test]
fn test_dispute_by_customer() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.dispute(
        &customer,
        &payment_id,
        &String::from_str(&env, "service not delivered"),
    );

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Disputed);
    assert_eq!(
        payment.dispute_reason,
        Some(String::from_str(&env, "service not delivered"))
    );
}

#[test]
#[should_panic(expected = "Not payment participant")]
fn test_dispute_unauthorized_caller() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);
    let random = Address::generate(&env);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.dispute(&random, &payment_id, &String::from_str(&env, "not allowed"));
}

#[test]
#[should_panic(expected = "Dispute already open")]
fn test_duplicate_dispute_rejected() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.dispute(&customer, &payment_id, &String::from_str(&env, "first"));
    client.dispute(&merchant, &payment_id, &String::from_str(&env, "second"));
}

#[test]
#[should_panic(expected = "Dispute window expired")]
fn test_dispute_after_window_rejected() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    env.ledger().set_sequence_number(111);
    client.dispute(&customer, &payment_id, &String::from_str(&env, "too late"));
}

#[test]
#[should_panic(expected = "Dispute is open")]
fn test_release_blocked_while_disputed() {
    let (env, client, _contract_id, admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.dispute(
        &customer,
        &payment_id,
        &String::from_str(&env, "hold funds"),
    );
    client.release(&admin, &payment_id);
}

#[test]
fn test_resolve_dispute_to_customer() {
    let (env, client, contract_id, admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.dispute(
        &merchant,
        &payment_id,
        &String::from_str(&env, "chargeback"),
    );
    client.resolve_dispute(&admin, &payment_id, &customer);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Expired);
    // Customer wins: no funds were ever released to the merchant, so
    // released_amount remains 0 (issue #51 fix).
    assert_eq!(payment.released_amount, 0);

    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&customer), 1_000_000_000);
    assert_eq!(token_client.balance(&contract_id), 0);
}

#[test]
fn test_resolve_dispute_to_merchant() {
    let (env, client, contract_id, admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.dispute(
        &customer,
        &payment_id,
        &String::from_str(&env, "investigate"),
    );
    client.resolve_dispute(&admin, &payment_id, &merchant);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Released);
    assert_eq!(payment.released_amount, 250_000_000);

    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&merchant), 250_000_000);
    assert_eq!(token_client.balance(&contract_id), 0);
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_resolve_dispute_unauthorized() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);
    let random = Address::generate(&env);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.dispute(
        &customer,
        &payment_id,
        &String::from_str(&env, "investigate"),
    );
    client.resolve_dispute(&random, &payment_id, &merchant);
}

#[test]
#[should_panic(expected = "Invalid dispute winner")]
fn test_resolve_dispute_invalid_winner() {
    let (env, client, _contract_id, admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 1);
    let random = Address::generate(&env);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    client.dispute(
        &merchant,
        &payment_id,
        &String::from_str(&env, "investigate"),
    );
    client.resolve_dispute(&admin, &payment_id, &random);
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_set_registry_unauthorized() {
    let (env, client, _contract_id, _admin, _customer, _merchant, _usdc, ..) = setup_env();
    let random = Address::generate(&env);
    let registry = Address::generate(&env);

    client.set_registry(&random, &Some(registry), &None);
}

// ---------------------------------------------------------------------------
// Merchant registry integration: deposit gating (#1016)
//                                                                          _
// Deploys the real merchant_registry contract as payment_escrow's registry.
// Deposit must be approved only when the merchant is Active AND KYC verified.
// ---------------------------------------------------------------------------

#[test]
fn test_deposit_allowed_when_registry_approved() {
    let (env, escrow, registry, admin, customer, merchant, _usdc, ..) = setup_with_registry();
    registry.set_kyc_status(&admin, &merchant, &true);

    let payment_id = make_id(&env, 42);
    escrow.deposit(
        &customer,
        &payment_id,
        &merchant,
        &100_000_000i128,
        &DEFAULT_PAYMENT_TTL,
        &AssetType::Usdc,
    );

    let payment = escrow.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Pending);
    assert_eq!(payment.amount, 100_000_000);
}

#[test]
#[should_panic(expected = "Merchant is not approved")]
fn test_deposit_blocked_when_kyc_not_verified() {
    let (env, escrow, _registry, _admin, customer, merchant, _usdc, ..) = setup_with_registry();
    let payment_id = make_id(&env, 43);

    escrow.deposit(
        &customer,
        &payment_id,
        &merchant,
        &100_000_000i128,
        &DEFAULT_PAYMENT_TTL,
        &AssetType::Usdc,
    );
}

#[test]
#[should_panic(expected = "Merchant is not approved")]
fn test_deposit_blocked_when_merchant_suspended() {
    let (env, escrow, registry, admin, customer, merchant, _usdc, ..) = setup_with_registry();
    registry.set_kyc_status(&admin, &merchant, &true);
    registry.suspend_merchant(&admin, &merchant);

    let payment_id = make_id(&env, 44);
    escrow.deposit(
        &customer,
        &payment_id,
        &merchant,
        &100_000_000i128,
        &DEFAULT_PAYMENT_TTL,
        &AssetType::Usdc,
    );
}

#[test]
#[should_panic(expected = "Merchant is not approved")]
fn test_deposit_blocked_for_unregistered_merchant() {
    let (env, escrow, _registry, _admin, customer, _merchant, _usdc, ..) = setup_with_registry();
    let unknown_merchant = Address::generate(&env);

    let payment_id = make_id(&env, 45);
    escrow.deposit(
        &customer,
        &payment_id,
        &unknown_merchant,
        &100_000_000i128,
        &DEFAULT_PAYMENT_TTL,
        &AssetType::Usdc,
    );
}

#[test]
fn test_emergency_drain_moves_all_funds_to_treasury() {
    let (
        env,
        client,
        contract_id,
        _admin,
        customer,
        merchant,
        usdc,
        _xlm,
        emergency_signer_one,
        emergency_signer_two,
        _emergency_signer_three,
        emergency_treasury,
    ) = setup_env();

    let payment_id = make_id(&env, 51);
    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);

    let drained = client.emergency_drain(
        &emergency_signer_one,
        &emergency_signer_one,
        &emergency_signer_two,
        &AssetType::Usdc,
    );
    assert_eq!(drained, 250_000_000);

    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&contract_id), 0);
    assert_eq!(token_client.balance(&emergency_treasury), 250_000_000);
}

#[test]
#[should_panic(expected = "Not emergency signer")]
fn test_emergency_drain_rejects_non_multisig_signer() {
    let (
        env,
        client,
        _contract_id,
        _admin,
        customer,
        merchant,
        _usdc,
        _xlm,
        emergency_signer_one,
        _emergency_signer_two,
        _emergency_signer_three,
        _emergency_treasury,
    ) = setup_env();

    let payment_id = make_id(&env, 52);
    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);
    let random = Address::generate(&env);

    client.emergency_drain(
        &emergency_signer_one,
        &emergency_signer_one,
        &random,
        &AssetType::Usdc,
    );
}

#[test]
#[should_panic(expected = "Emergency drain cooldown active")]
fn test_emergency_drain_cooldown_prevents_repeated_drain() {
    let (
        env,
        client,
        contract_id,
        admin,
        customer,
        merchant,
        usdc,
        _xlm,
        emergency_signer_one,
        emergency_signer_two,
        _emergency_signer_three,
        _emergency_treasury,
    ) = setup_env();

    let payment_id_a = make_id(&env, 53);
    deposit_default_ttl(
        &client,
        &customer,
        &payment_id_a,
        &merchant,
        100_000_000i128,
    );
    client.emergency_drain(
        &emergency_signer_one,
        &emergency_signer_one,
        &emergency_signer_two,
        &AssetType::Usdc,
    );

    // The drain paused the contract.  Resume it and re-fund so we can deposit
    // a second payment, then attempt a second drain — which must be blocked by
    // the cooldown, not the pause.
    token::StellarAssetClient::new(&env, &usdc).mint(&contract_id, &100_000_000i128);
    client.resume(&admin, &emergency_signer_one, &emergency_signer_two);

    let payment_id_b = make_id(&env, 54);
    deposit_default_ttl(
        &client,
        &customer,
        &payment_id_b,
        &merchant,
        100_000_000i128,
    );
    // This second drain attempt must panic with the cooldown message because
    // the cooldown period has not yet elapsed.
    client.emergency_drain(
        &emergency_signer_one,
        &emergency_signer_one,
        &emergency_signer_two,
        &AssetType::Usdc,
    );
}

#[test]
fn test_dispute_after_partial_release_resolves_to_customer() {
    let (env, client, contract_id, admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 55);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);

    client.release_partial(&admin, &payment_id, &100_000_000i128);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Pending);
    assert_eq!(payment.released_amount, 100_000_000);
    assert_eq!(client.get_balance(&payment_id), 150_000_000);

    client.dispute(
        &customer,
        &payment_id,
        &String::from_str(&env, "unsatisfactory delivery"),
    );

    client.resolve_dispute(&admin, &payment_id, &customer);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Expired);
    // Customer wins the dispute over the remaining 150M. The 100M already
    // released to the merchant is not clawed back, so released_amount stays
    // at 100M (issue #51 fix).
    assert_eq!(payment.released_amount, 100_000_000);

    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&customer), 900_000_000);
    assert_eq!(token_client.balance(&merchant), 100_000_000);
    assert_eq!(token_client.balance(&contract_id), 0);
}

#[test]
fn test_dispute_after_partial_release_resolves_to_merchant() {
    let (env, client, contract_id, admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 56);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 250_000_000i128);

    client.release_partial(&admin, &payment_id, &100_000_000i128);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Pending);
    assert_eq!(payment.released_amount, 100_000_000);
    assert_eq!(client.get_balance(&payment_id), 150_000_000);

    client.dispute(
        &merchant,
        &payment_id,
        &String::from_str(&env, "customer objection to chargeback"),
    );

    client.resolve_dispute(&admin, &payment_id, &merchant);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Released);
    assert_eq!(payment.released_amount, 250_000_000);

    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&customer), 750_000_000);
    assert_eq!(token_client.balance(&merchant), 250_000_000);
    assert_eq!(token_client.balance(&contract_id), 0);
}

// ---------------------------------------------------------------------------
// Issue #56: set_registry must reject self-referential registry address
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "Registry cannot be self address")]
fn test_set_registry_self_address_reverts() {
    let (env, client, contract_id, admin, ..) = setup_env();
    // Passing the escrow contract's own address as the registry must panic.
    client.set_registry(&admin, &Some(contract_id.clone()), &None);
    let _ = env;
}

#[test]
fn test_set_registry_external_address_succeeds() {
    let (env, client, _contract_id, admin, ..) = setup_env();
    let external_registry = Address::generate(&env);
    // An external address must be accepted without panic.
    client.set_registry(&admin, &Some(external_registry.clone()), &None);
    assert_eq!(client.get_registry(), Some(external_registry));
}

// ---------------------------------------------------------------------------
// Issue #53: set_max_ttl_ledgers must be >= default_ttl_ledgers;
//            set_default_ttl_ledgers must be <= max_ttl_ledgers
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "Max TTL cannot be less than default TTL")]
fn test_set_max_ttl_ledgers_below_default_reverts() {
    let (_env, client, _contract_id, admin, ..) = setup_env();
    // DEFAULT_PAYMENT_TTL == 100; setting max to 50 must panic.
    client.set_max_ttl_ledgers(&admin, &50u32);
}

#[test]
fn test_set_max_ttl_ledgers_equal_to_default_succeeds() {
    let (_env, client, _contract_id, admin, ..) = setup_env();
    // Setting max == default must succeed.
    client.set_max_ttl_ledgers(&admin, &DEFAULT_PAYMENT_TTL);
    assert_eq!(client.get_max_ttl_ledgers(), DEFAULT_PAYMENT_TTL);
}

#[test]
fn test_set_max_ttl_ledgers_above_default_succeeds() {
    let (_env, client, _contract_id, admin, ..) = setup_env();
    client.set_max_ttl_ledgers(&admin, &(DEFAULT_PAYMENT_TTL * 2));
    assert_eq!(client.get_max_ttl_ledgers(), DEFAULT_PAYMENT_TTL * 2);
}

#[test]
#[should_panic(expected = "Default TTL cannot exceed max TTL")]
fn test_set_default_ttl_ledgers_above_max_reverts() {
    let (_env, client, _contract_id, admin, ..) = setup_env();
    // max_ttl defaults to DEFAULT_MAX_TTL_LEDGERS (518_400).
    // Set max to a small value, then try to push default above it.
    client.set_max_ttl_ledgers(&admin, &200u32);
    client.set_default_ttl_ledgers(&admin, &201u32);
}

#[test]
fn test_set_default_ttl_ledgers_equal_to_max_succeeds() {
    let (_env, client, _contract_id, admin, ..) = setup_env();
    client.set_max_ttl_ledgers(&admin, &200u32);
    client.set_default_ttl_ledgers(&admin, &200u32);
    assert_eq!(client.get_default_ttl_ledgers(), 200u32);
}

#[test]
fn test_set_default_ttl_ledgers_below_max_succeeds() {
    let (_env, client, _contract_id, admin, ..) = setup_env();
    client.set_max_ttl_ledgers(&admin, &500u32);
    client.set_default_ttl_ledgers(&admin, &200u32);
    assert_eq!(client.get_default_ttl_ledgers(), 200u32);
}

// ---------------------------------------------------------------------------
// Issue #54: set_max_dispute_window_ledgers must not exceed max_ttl_ledgers
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "Max dispute window cannot exceed max TTL")]
fn test_set_max_dispute_window_above_max_ttl_reverts() {
    let (_env, client, _contract_id, admin, ..) = setup_env();
    // max_ttl defaults to DEFAULT_MAX_TTL_LEDGERS (518_400).
    // Set a low max_ttl then try to exceed it with the dispute window.
    client.set_max_ttl_ledgers(&admin, &200u32);
    client.set_max_dispute_window_ledgers(&admin, &201u32);
}

#[test]
fn test_set_max_dispute_window_equal_to_max_ttl_succeeds() {
    let (_env, client, _contract_id, admin, ..) = setup_env();
    client.set_max_ttl_ledgers(&admin, &200u32);
    client.set_max_dispute_window_ledgers(&admin, &200u32);
    assert_eq!(client.get_max_dispute_window_ledgers(), 200u32);
}

#[test]
fn test_set_max_dispute_window_below_max_ttl_succeeds() {
    let (_env, client, _contract_id, admin, ..) = setup_env();
    client.set_max_ttl_ledgers(&admin, &500u32);
    client.set_max_dispute_window_ledgers(&admin, &300u32);
    assert_eq!(client.get_max_dispute_window_ledgers(), 300u32);
}

// ---------------------------------------------------------------------------
// Issue #55: resolve_dispute_split — split / partial settlement
// ---------------------------------------------------------------------------

#[test]
fn test_resolve_dispute_split_70_30() {
    let (env, client, contract_id, admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 80);

    // Deposit 100_000_000 units.
    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 100_000_000i128);

    // Customer opens a dispute.
    client.dispute(
        &customer,
        &payment_id,
        &String::from_str(&env, "partial non-delivery"),
    );

    // Admin resolves with 70% to merchant, 30% to customer.
    let merchant_cut = 70_000_000i128;
    let customer_cut = 30_000_000i128;
    client.resolve_dispute_split(&admin, &payment_id, &merchant_cut, &customer_cut);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Released);
    assert_eq!(payment.released_amount, 100_000_000);
    assert_eq!(client.get_balance(&payment_id), 0);

    let token_client = token::Client::new(&env, &usdc);
    // Customer started with 1_000_000_000, deposited 100_000_000, gets 30_000_000 back.
    assert_eq!(token_client.balance(&customer), 930_000_000);
    assert_eq!(token_client.balance(&merchant), 70_000_000);
    assert_eq!(token_client.balance(&contract_id), 0);
}

#[test]
#[should_panic(expected = "Split amounts must sum to remaining balance")]
fn test_resolve_dispute_split_wrong_sum_reverts() {
    let (env, client, _contract_id, admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 81);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 100_000_000i128);
    client.dispute(&customer, &payment_id, &String::from_str(&env, "dispute"));

    // 60 + 30 = 90, not 100 → must panic.
    client.resolve_dispute_split(&admin, &payment_id, &60_000_000i128, &30_000_000i128);
}

#[test]
#[should_panic(expected = "Dispute is not open")]
fn test_resolve_dispute_split_requires_disputed_status() {
    let (env, client, _contract_id, admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 82);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 100_000_000i128);
    // No dispute opened — must panic.
    client.resolve_dispute_split(&admin, &payment_id, &50_000_000i128, &50_000_000i128);
}

#[test]
#[should_panic(expected = "Not admin")]
fn test_resolve_dispute_split_unauthorized() {
    let (env, client, _contract_id, _admin, customer, merchant, _usdc, ..) = setup_env();
    let payment_id = make_id(&env, 83);
    let random = Address::generate(&env);

    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 100_000_000i128);
    client.dispute(&customer, &payment_id, &String::from_str(&env, "dispute"));
    client.resolve_dispute_split(&random, &payment_id, &50_000_000i128, &50_000_000i128);
}

#[test]
fn test_resolve_dispute_split_after_partial_release() {
    let (env, client, contract_id, admin, customer, merchant, usdc, ..) = setup_env();
    let payment_id = make_id(&env, 84);

    // Deposit 200_000_000, release 50_000_000 to merchant first.
    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 200_000_000i128);
    client.release_partial(&admin, &payment_id, &50_000_000i128);

    // Customer disputes; remaining balance is 150_000_000.
    client.dispute(
        &customer,
        &payment_id,
        &String::from_str(&env, "partial dispute"),
    );

    // Split the remaining 150_000_000: 90_000_000 to merchant, 60_000_000 to customer.
    client.resolve_dispute_split(&admin, &payment_id, &90_000_000i128, &60_000_000i128);

    let payment = client.get_payment(&payment_id);
    assert_eq!(payment.status, PaymentStatus::Released);
    assert_eq!(payment.released_amount, 200_000_000);

    let token_client = token::Client::new(&env, &usdc);
    // Merchant: 50 (partial) + 90 (split) = 140_000_000.
    assert_eq!(token_client.balance(&merchant), 140_000_000);
    // Customer: started 1_000_000_000, deposited 200_000_000, gets 60_000_000 back → 860_000_000.
    assert_eq!(token_client.balance(&customer), 860_000_000);
    assert_eq!(token_client.balance(&contract_id), 0);
}

#[test]
fn test_rotate_emergency_signer_replaces_retired_and_enables_new_signer() {
    use soroban_sdk::{testutils::Events as _, IntoVal};

    let (
        env,
        client,
        contract_id,
        _admin,
        customer,
        merchant,
        usdc,
        _xlm,
        signer_one,
        signer_two,
        signer_three,
        treasury,
    ) = setup_env();

    let new_signer = Address::generate(&env);

    client.rotate_emergency_signer(
        &signer_one,
        &signer_one,
        &signer_two,
        &signer_three,
        &new_signer,
    );

    // Audit event was published on the rotate_emergency_signer invocation.
    let events = env.events().all();
    let (_addr, topics, _data) = events.last().unwrap();
    let expected_topics: soroban_sdk::Vec<soroban_sdk::Val> = (
        String::from_str(&env, "ESCROW"),
        String::from_str(&env, "emergency_signer_rotated"),
    )
        .into_val(&env);
    assert_eq!(topics, expected_topics);

    let roster = client.get_emergency_signers();
    assert_eq!(roster.len(), 3);
    assert!(roster.iter().any(|s| s == signer_one));
    assert!(roster.iter().any(|s| s == signer_two));
    assert!(roster.iter().any(|s| s == new_signer));
    assert!(!roster.iter().any(|s| s == signer_three));

    // Retired signer loses eligibility.
    let payment_id = make_id(&env, 90);
    deposit_default_ttl(&client, &customer, &payment_id, &merchant, 100_000_000i128);
    assert!(client
        .try_emergency_drain(&signer_one, &signer_one, &signer_three, &AssetType::Usdc)
        .is_err());

    // Replacement signer can participate in quorum.
    let drained = client.emergency_drain(&signer_one, &signer_one, &new_signer, &AssetType::Usdc);
    assert_eq!(drained, 100_000_000);
    let token_client = token::Client::new(&env, &usdc);
    assert_eq!(token_client.balance(&contract_id), 0);
    assert_eq!(token_client.balance(&treasury), 100_000_000);
}

#[test]
fn test_rotate_emergency_signer_rejects_invalid_roster_or_quorum() {
    let (
        env,
        client,
        _contract_id,
        _admin,
        _customer,
        _merchant,
        _usdc,
        _xlm,
        signer_one,
        signer_two,
        signer_three,
        _treasury,
    ) = setup_env();

    let outsider = Address::generate(&env);
    let new_signer = Address::generate(&env);

    // Non-signer in quorum.
    assert!(client
        .try_rotate_emergency_signer(
            &outsider,
            &outsider,
            &signer_two,
            &signer_three,
            &new_signer
        )
        .is_err());
    // Duplicate quorum signers.
    assert!(client
        .try_rotate_emergency_signer(
            &signer_one,
            &signer_one,
            &signer_one,
            &signer_three,
            &new_signer
        )
        .is_err());
    // Old signer not in roster.
    assert!(client
        .try_rotate_emergency_signer(
            &signer_one,
            &signer_one,
            &signer_two,
            &outsider,
            &new_signer
        )
        .is_err());
    // New signer already in roster.
    assert!(client
        .try_rotate_emergency_signer(
            &signer_one,
            &signer_one,
            &signer_two,
            &signer_three,
            &signer_one
        )
        .is_err());
    // Same old and new signer.
    assert!(client
        .try_rotate_emergency_signer(
            &signer_one,
            &signer_one,
            &signer_two,
            &signer_three,
            &signer_three
        )
        .is_err());

    // Roster unchanged.
    let roster = client.get_emergency_signers();
    assert_eq!(roster.len(), 3);
    assert!(roster.iter().any(|s| s == signer_three));
}

#[test]
fn test_apply_upgrade_emits_applied_event_on_success() {
    use soroban_sdk::{testutils::Events as _, Bytes, IntoVal, Val};

    let (env, client, contract_id, admin, ..) = setup_env();
    env.ledger().with_mut(|li| {
        li.min_temp_entry_ttl = 300_000;
        li.min_persistent_entry_ttl = 300_000;
        li.max_entry_ttl = 300_000;
    });
    env.as_contract(&contract_id, || {
        env.storage().instance().extend_ttl(200_000, 200_000);
    });

    // Minimal valid Soroban WASM with `contractenvmetav0` (interface v22.0) and
    // `contractmetav0` custom sections.
    const MINIMAL_SOROBAN_WASM: &[u8] = &[
        // WASM header
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        // Custom section: contractenvmetav0 (1 + 17 + 12 = 30 bytes payload)
        0x00, 0x1e, 0x11, b'c', b'o', b'n', b't', b'r', b'a', b'c', b't', b'e', b'n', b'v', b'm',
        b'e', b't', b'a', b'v', b'0', 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x16, 0x00, 0x00,
        0x00, 0x00, // Custom section: contractmetav0 (1 + 14 = 15 bytes payload)
        0x00, 0x0f, 0x0e, b'c', b'o', b'n', b't', b'r', b'a', b'c', b't', b'm', b'e', b't', b'a',
        b'v', b'0',
    ];
    let wasm = Bytes::from_slice(&env, MINIMAL_SOROBAN_WASM);
    let new_hash = env.deployer().upload_contract_wasm(wasm);

    client.schedule_upgrade(&admin, &new_hash);
    let (_pending_hash, apply_ledger) = client.get_pending_upgrade().unwrap();
    env.ledger().set_sequence_number(apply_ledger);

    client.apply_upgrade(&admin);

    let events = env.events().all();
    let expected_topics: soroban_sdk::Vec<Val> = (
        String::from_str(&env, "ESCROW"),
        String::from_str(&env, "upgrade_applied"),
    )
        .into_val(&env);
    let has_applied = events
        .iter()
        .any(|(_addr, topics, _data)| topics == expected_topics);
    assert!(has_applied, "expected upgrade_applied event to be emitted");
    let stored_version: u32 = env.as_contract(&contract_id, || {
        env.storage().instance().get(&DataKey::Version).unwrap()
    });
    assert_eq!(stored_version, 2);
}

#[test]
fn test_failed_upgrade_leaves_no_applied_event() {
    use soroban_sdk::{testutils::Events as _, IntoVal, Val};

    let (env, client, contract_id, admin, ..) = setup_env();
    env.ledger().with_mut(|li| {
        li.min_temp_entry_ttl = 300_000;
        li.min_persistent_entry_ttl = 300_000;
        li.max_entry_ttl = 300_000;
    });
    env.as_contract(&contract_id, || {
        env.storage().instance().extend_ttl(200_000, 200_000);
    });
    let nonexistent_hash = BytesN::from_array(&env, &[0xAB; 32]);

    client.schedule_upgrade(&admin, &nonexistent_hash);
    let (_pending_hash, apply_ledger) = client.get_pending_upgrade().unwrap();
    env.ledger().set_sequence_number(apply_ledger);

    assert!(client.try_apply_upgrade(&admin).is_err());

    let events = env.events().all();
    let expected_topics: soroban_sdk::Vec<Val> = (
        String::from_str(&env, "ESCROW"),
        String::from_str(&env, "upgrade_applied"),
    )
        .into_val(&env);
    let has_applied = events
        .iter()
        .any(|(_addr, topics, _data)| topics == expected_topics);
    assert!(
        !has_applied,
        "failed upgrade must not commit an upgrade_applied event"
    );
    assert_eq!(client.get_version(), 1);
}

// ---------------------------------------------------------------------------
// Issue #391: Default TTL usable by deposit callers
// ---------------------------------------------------------------------------

#[test]
fn test_deposit_explicit_and_default_ttl_and_future_config_change() {
    let (env, client, _contract_id, admin, customer, merchant, _usdc, ..) = setup_env();
    // setup_env sets ledger sequence to 10 and default TTL to 100.
    let explicit_id = make_id(&env, 191);
    let default_v1_id = make_id(&env, 192);
    let default_v2_id = make_id(&env, 193);

    client.deposit(
        &customer,
        &explicit_id,
        &merchant,
        &100_000_000i128,
        &150u32,
        &AssetType::Usdc,
    );
    client.deposit_with_default_ttl(
        &customer,
        &default_v1_id,
        &merchant,
        &100_000_000i128,
        &AssetType::Usdc,
    );

    assert_eq!(client.get_expiry(&explicit_id), 160);
    assert_eq!(client.get_expiry(&default_v1_id), 110);

    // Updating the default TTL must only affect future deposits.
    client.set_default_ttl_ledgers(&admin, &250u32);
    assert_eq!(client.get_expiry(&explicit_id), 160);
    assert_eq!(client.get_expiry(&default_v1_id), 110);

    client.deposit_with_default_ttl(
        &customer,
        &default_v2_id,
        &merchant,
        &100_000_000i128,
        &AssetType::Usdc,
    );
    assert_eq!(client.get_expiry(&default_v2_id), 260);
}

// ---------------------------------------------------------------------------
// Issue #392: Asset identity in deposit events + historical decoder fixture
// ---------------------------------------------------------------------------

#[soroban_sdk::contracttype]
#[derive(Clone, Debug, PartialEq)]
struct LegacyDepositEventV1 {
    payment_id: BytesN<32>,
    customer: Address,
    merchant: Address,
    amount: i128,
    expiry: u32,
}

#[derive(Clone, Debug, PartialEq)]
struct DecodedDepositEvent {
    payment_id: BytesN<32>,
    customer: Address,
    merchant: Address,
    amount: i128,
    expiry: u32,
    asset_type: Option<AssetType>,
}

fn decode_deposit_event_compat(env: &Env, payload: &soroban_sdk::Val) -> DecodedDepositEvent {
    use soroban_sdk::{Map, Symbol, TryFromVal, Val};

    let fields: Map<Symbol, Val> =
        Map::try_from_val(env, payload).expect("deposit event payload must be a Soroban map");
    if fields.contains_key(Symbol::new(env, "asset_type")) {
        let v2 = DepositEvent::try_from_val(env, payload).expect("valid v2 DepositEvent");
        return DecodedDepositEvent {
            payment_id: v2.payment_id,
            customer: v2.customer,
            merchant: v2.merchant,
            amount: v2.amount,
            expiry: v2.expiry,
            asset_type: Some(v2.asset_type),
        };
    }

    let v1 = LegacyDepositEventV1::try_from_val(env, payload)
        .expect("payload must match either v2 or legacy v1 DepositEvent");
    DecodedDepositEvent {
        payment_id: v1.payment_id,
        customer: v1.customer,
        merchant: v1.merchant,
        amount: v1.amount,
        expiry: v1.expiry,
        asset_type: None,
    }
}

#[test]
fn test_deposit_events_include_asset_for_xlm_and_usdc_and_decode_historical_v1() {
    use soroban_sdk::{testutils::Events as _, IntoVal, TryFromVal, Val};

    let (env, client, _contract_id, _admin, customer, merchant, _usdc, xlm, ..) = setup_env();
    token::StellarAssetClient::new(&env, &xlm).mint(&customer, &500_000_000i128);

    let deposit_topic: soroban_sdk::Vec<Val> = (
        String::from_str(&env, "ESCROW"),
        String::from_str(&env, "deposit"),
    )
        .into_val(&env);

    // 1. USDC deposit emits AssetType::Usdc
    let usdc_id = make_id(&env, 201);
    client.deposit(
        &customer,
        &usdc_id,
        &merchant,
        &120_000_000i128,
        &DEFAULT_PAYMENT_TTL,
        &AssetType::Usdc,
    );
    let usdc_event = env.events().all().last().unwrap();
    assert_eq!(usdc_event.1, deposit_topic);
    let usdc_payload = DepositEvent::try_from_val(&env, &usdc_event.2).unwrap();
    assert_eq!(usdc_payload.payment_id, usdc_id);
    assert_eq!(usdc_payload.amount, 120_000_000);
    assert_eq!(usdc_payload.asset_type, AssetType::Usdc);
    assert_eq!(
        decode_deposit_event_compat(&env, &usdc_event.2).asset_type,
        Some(AssetType::Usdc)
    );

    // 2. XLM deposit emits AssetType::Xlm
    let xlm_id = make_id(&env, 202);
    client.deposit(
        &customer,
        &xlm_id,
        &merchant,
        &80_000_000i128,
        &DEFAULT_PAYMENT_TTL,
        &AssetType::Xlm,
    );
    let xlm_event = env.events().all().last().unwrap();
    assert_eq!(xlm_event.1, deposit_topic);
    let xlm_payload = DepositEvent::try_from_val(&env, &xlm_event.2).unwrap();
    assert_eq!(xlm_payload.payment_id, xlm_id);
    assert_eq!(xlm_payload.amount, 80_000_000);
    assert_eq!(xlm_payload.asset_type, AssetType::Xlm);
    assert_eq!(
        decode_deposit_event_compat(&env, &xlm_event.2).asset_type,
        Some(AssetType::Xlm)
    );

    // 3. Historical v1 event payload without asset_type still decodes cleanly
    let historical_v1_val: Val = LegacyDepositEventV1 {
        payment_id: make_id(&env, 203),
        customer: customer.clone(),
        merchant: merchant.clone(),
        amount: 50_000_000,
        expiry: 110,
    }
    .into_val(&env);
    let decoded_v1 = decode_deposit_event_compat(&env, &historical_v1_val);
    assert_eq!(decoded_v1.amount, 50_000_000);
    assert_eq!(decoded_v1.asset_type, None);
}

// ---------------------------------------------------------------------------
// Issue #394: Separate two-asset emergency drain cooldown accounting
// ---------------------------------------------------------------------------

#[test]
fn test_emergency_drain_two_asset_incident_and_independent_cooldowns() {
    let (
        env,
        client,
        contract_id,
        admin,
        customer,
        merchant,
        usdc,
        xlm,
        emergency_signer_one,
        emergency_signer_two,
        _emergency_signer_three,
        emergency_treasury,
    ) = setup_env();

    token::StellarAssetClient::new(&env, &xlm).mint(&customer, &500_000_000i128);

    // Both USDC and XLM are escrowed in the contract.
    deposit_default_ttl(
        &client,
        &customer,
        &make_id(&env, 211),
        &merchant,
        200_000_000i128,
    );
    client.deposit(
        &customer,
        &make_id(&env, 212),
        &merchant,
        &150_000_000i128,
        &DEFAULT_PAYMENT_TTL,
        &AssetType::Xlm,
    );

    // Step 1: Drain USDC during incident.
    let drained_usdc = client.emergency_drain(
        &emergency_signer_one,
        &emergency_signer_one,
        &emergency_signer_two,
        &AssetType::Usdc,
    );
    assert_eq!(drained_usdc, 200_000_000);

    // Step 2: Immediately drain XLM in the same ledger — must NOT be blocked by USDC cooldown.
    let drained_xlm = client.emergency_drain(
        &emergency_signer_one,
        &emergency_signer_one,
        &emergency_signer_two,
        &AssetType::Xlm,
    );
    assert_eq!(drained_xlm, 150_000_000);

    let usdc_client = token::Client::new(&env, &usdc);
    let xlm_client = token::Client::new(&env, &xlm);
    assert_eq!(usdc_client.balance(&contract_id), 0);
    assert_eq!(xlm_client.balance(&contract_id), 0);
    assert_eq!(usdc_client.balance(&emergency_treasury), 200_000_000);
    assert_eq!(xlm_client.balance(&emergency_treasury), 150_000_000);

    // Step 3: Resume and re-fund both assets; repeat drains before cooldown must fail per asset.
    client.resume(&admin, &emergency_signer_one, &emergency_signer_two);
    token::StellarAssetClient::new(&env, &usdc).mint(&contract_id, &50_000_000i128);
    token::StellarAssetClient::new(&env, &xlm).mint(&contract_id, &40_000_000i128);

    env.ledger()
        .set_sequence_number(10 + EMERGENCY_COOLDOWN_LEDGERS - 1);
    assert!(client
        .try_emergency_drain(
            &emergency_signer_one,
            &emergency_signer_one,
            &emergency_signer_two,
            &AssetType::Usdc,
        )
        .is_err());
    assert!(client
        .try_emergency_drain(
            &emergency_signer_one,
            &emergency_signer_one,
            &emergency_signer_two,
            &AssetType::Xlm,
        )
        .is_err());

    // Step 4: Once cooldown elapses, both assets can be drained again.
    env.ledger()
        .set_sequence_number(10 + EMERGENCY_COOLDOWN_LEDGERS);
    assert_eq!(
        client.emergency_drain(
            &emergency_signer_one,
            &emergency_signer_one,
            &emergency_signer_two,
            &AssetType::Usdc,
        ),
        50_000_000
    );
    assert_eq!(
        client.emergency_drain(
            &emergency_signer_one,
            &emergency_signer_one,
            &emergency_signer_two,
            &AssetType::Xlm,
        ),
        40_000_000
    );
}
