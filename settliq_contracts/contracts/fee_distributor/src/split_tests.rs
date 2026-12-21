#![cfg(test)]

use soroban_sdk::{
    testutils::Address as _,
    token::{Client as TokenClient, StellarAssetClient},
    Address, Env, U256,
};

use crate::{FeeDistributorContract, FeeDistributorContractClient};

struct Setup<'a> {
    env: Env,
    treasury: Address,
    lp: Address,
    caller: Address,
    token: TokenClient<'a>,
    client: FeeDistributorContractClient<'a>,
}

fn setup(lp_share_bps: i128, amount: i128) -> Setup<'static> {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let lp = Address::generate(&env);
    let caller = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token_id = env.register_stellar_asset_contract_v2(token_admin);
    let sac = StellarAssetClient::new(&env, &token_id.address());

    let contract_id = env.register(
        FeeDistributorContract,
        (
            &admin,
            &treasury,
            &lp,
            lp_share_bps,
            &token_id.address(),
            &caller,
        ),
    );
    sac.mint(&contract_id, &amount);

    let client = FeeDistributorContractClient::new(&env, &contract_id);
    let token = TokenClient::new(&env, &token_id.address());
    Setup {
        env,
        treasury,
        lp,
        caller,
        token,
        client,
    }
}

fn reference_split(env: &Env, amount: i128, lp_share_bps: i128) -> (i128, i128) {
    let product = U256::from_u128(env, amount as u128)
        .mul(&U256::from_u128(env, lp_share_bps as u128));
    let lp_amount = product
        .div(&U256::from_u128(env, 10_000))
        .to_u128()
        .unwrap() as i128;
    (lp_amount, amount - lp_amount)
}

#[test]
fn test_near_limit_split_5000_bps() {
    let amount = i128::MAX;
    let s = setup(5_000, amount);
    let (expected_lp, expected_treasury) = reference_split(&s.env, amount, 5_000);

    s.client.distribute(&s.caller, &s.token.address, &amount);

    assert_eq!(s.token.balance(&s.lp), expected_lp);
    assert_eq!(s.token.balance(&s.treasury), expected_treasury);
    assert_eq!(
        s.token.balance(&s.lp) + s.token.balance(&s.treasury),
        amount
    );
}

#[test]
fn test_near_limit_split_3333_bps() {
    let amount = i128::MAX;
    let s = setup(3_333, amount);
    let (expected_lp, expected_treasury) = reference_split(&s.env, amount, 3_333);

    s.client.distribute(&s.caller, &s.token.address, &amount);

    assert_eq!(s.token.balance(&s.lp), expected_lp);
    assert_eq!(s.token.balance(&s.treasury), expected_treasury);
    assert_eq!(
        s.token.balance(&s.lp) + s.token.balance(&s.treasury),
        amount
    );
}

#[test]
fn test_near_limit_split_extreme_shares() {
    let amount = i128::MAX;
    for share in [0i128, 1, 9_999, 10_000] {
        let s = setup(share, amount);
        let (expected_lp, expected_treasury) = reference_split(&s.env, amount, share);

        s.client.distribute(&s.caller, &s.token.address, &amount);

        assert_eq!(s.token.balance(&s.lp), expected_lp);
        assert_eq!(s.token.balance(&s.treasury), expected_treasury);
        assert_eq!(
            s.token.balance(&s.lp) + s.token.balance(&s.treasury),
            amount
        );
    }
}
