#![cfg(test)]

use soroban_sdk::{
    testutils::Address as _,
    token::{Client as TokenClient, StellarAssetClient},
    vec, Address, Env, Vec,
};

use crate::{
    DataKey, FeeDistributorContract, FeeDistributorContractClient, MAX_ALLOWED_TOKENS,
};

struct Setup<'a> {
    env: Env,
    admin: Address,
    caller: Address,
    contract_id: Address,
    token_address: Address,
    client: FeeDistributorContractClient<'a>,
}

fn setup() -> Setup<'static> {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let lp = Address::generate(&env);
    let caller = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token_id = env.register_stellar_asset_contract_v2(token_admin);
    let token_address = token_id.address();
    let sac = StellarAssetClient::new(&env, &token_address);

    let contract_id = env.register(
        FeeDistributorContract,
        (&admin, &treasury, &lp, 5_000i128, &token_address, &caller),
    );
    sac.mint(&contract_id, &1_000_000);

    let client = FeeDistributorContractClient::new(&env, &contract_id);

    Setup {
        env,
        admin,
        caller,
        contract_id,
        token_address,
        client,
    }
}

#[test]
fn test_duplicate_add_is_a_noop() {
    let s = setup();
    let extra = Address::generate(&s.env);

    s.client.add_allowed_token(&s.admin, &extra);
    assert_eq!(s.client.get_allowed_tokens().len(), 2);

    // Adding the same token again must not duplicate or consume a slot.
    s.client.add_allowed_token(&s.admin, &extra);
    assert_eq!(s.client.get_allowed_tokens().len(), 2);
}

#[test]
fn test_roster_respects_upper_boundary() {
    let s = setup();

    // The constructor seeds one token, so add up to the cap.
    let mut added = Vec::new(&s.env);
    for _ in 1..MAX_ALLOWED_TOKENS {
        let token = Address::generate(&s.env);
        s.client.add_allowed_token(&s.admin, &token);
        added.push_back(token);
    }
    assert_eq!(s.client.get_allowed_tokens().len(), MAX_ALLOWED_TOKENS);

    // One more token must be rejected.
    let overflow_token = Address::generate(&s.env);
    let result = s
        .client
        .try_add_allowed_token(&s.admin, &overflow_token);
    assert!(result.is_err());
    assert_eq!(s.client.get_allowed_tokens().len(), MAX_ALLOWED_TOKENS);

    // Removing a token frees a slot for a new one.
    s.client.remove_allowed_token(&s.admin, &added.get(0).unwrap());
    assert_eq!(s.client.get_allowed_tokens().len(), MAX_ALLOWED_TOKENS - 1);
    s.client.add_allowed_token(&s.admin, &overflow_token);
    assert_eq!(s.client.get_allowed_tokens().len(), MAX_ALLOWED_TOKENS);
}

#[test]
fn test_legacy_roster_without_index_still_works() {
    let s = setup();

    // Deploy a second token and mint it to the distributor.
    let legacy_admin = Address::generate(&s.env);
    let legacy_id = s
        .env
        .register_stellar_asset_contract_v2(legacy_admin);
    let legacy_token = legacy_id.address();
    StellarAssetClient::new(&s.env, &legacy_token).mint(&s.contract_id, &1_000_000);

    let seeded = s.token_address.clone();
    let legacy_for_storage = legacy_token.clone();
    // Simulate a pre-index roster: the vector has the entry, but there is no
    // DataKey::AllowedToken flag for the legacy token.
    s.env.as_contract(&s.contract_id, || {
        let tokens: Vec<Address> = vec![&s.env, seeded, legacy_for_storage];
        s.env
            .storage()
            .instance()
            .set(&DataKey::AllowedTokens, &tokens);
    });

    // Distribution using the legacy roster entry succeeds.
    s.client.distribute(&s.caller, &legacy_token, &10_000);
    let legacy_client = TokenClient::new(&s.env, &legacy_token);
    assert_eq!(legacy_client.balance(&s.client.address), 990_000);

    // Re-adding a legacy token is a no-op and does not duplicate it.
    s.client.add_allowed_token(&s.admin, &legacy_token);
    assert_eq!(s.client.get_allowed_tokens().len(), 2);

    // Removing a legacy token writes the indexed flag and blocks it.
    s.client.remove_allowed_token(&s.admin, &legacy_token);
    let result = s.client.try_distribute(&s.caller, &legacy_token, &10_000);
    assert!(result.is_err());

    // The original seeded token still works.
    s.client.distribute(&s.caller, &s.token_address, &10_000);
}
