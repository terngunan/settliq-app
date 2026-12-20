#![cfg(test)]

use soroban_sdk::{
    testutils::{Address as _, Events as _},
    vec, Address, Env, IntoVal, Symbol, TryFromVal, Val, Vec,
};

use crate::{
    FeeDistributorContract, FeeDistributorContractClient, TokenAllowlistChangedEvent,
};

struct Setup<'a> {
    env: Env,
    admin: Address,
    client: FeeDistributorContractClient<'a>,
}

fn setup() -> Setup<'static> {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    let lp = Address::generate(&env);
    let caller = Address::generate(&env);
    let token = Address::generate(&env);

    let contract_id = env.register(
        FeeDistributorContract,
        (&admin, &treasury, &lp, 5_000i128, &token, &caller),
    );
    let client = FeeDistributorContractClient::new(&env, &contract_id);
    Setup { env, admin, client }
}

fn last_allowlist_event(
    env: &Env,
    token: &Address,
    action: &str,
) -> bool {
    let events = env.events().all();
    let Some((_, topics, data)) = events.last() else {
        return false;
    };
    let expected_topics: Vec<Val> = vec![
        env,
        Symbol::new(env, "FEE_DISTRIBUTOR").into_val(env),
        Symbol::new(env, "token_allowlist_changed").into_val(env),
    ];
    let expected = TokenAllowlistChangedEvent {
        token: token.clone(),
        action: Symbol::new(env, action),
    };
    topics == expected_topics
        && TokenAllowlistChangedEvent::try_from_val(env, &data).ok() == Some(expected)
}

#[test]
fn test_add_and_remove_emit_allowlist_events() {
    let s = setup();
    let token = Address::generate(&s.env);

    // Add emits an "added" event naming the token.
    s.client.add_allowed_token(&s.admin, &token);
    assert!(last_allowlist_event(&s.env, &token, "added"));

    // Repeating the add is a no-op and emits no event.
    s.client.add_allowed_token(&s.admin, &token);
    assert!(s.env.events().all().is_empty());

    // Remove emits a "removed" event naming the token.
    s.client.remove_allowed_token(&s.admin, &token);
    assert!(last_allowlist_event(&s.env, &token, "removed"));

    // Repeating the remove is a no-op and emits no event.
    s.client.remove_allowed_token(&s.admin, &token);
    assert!(s.env.events().all().is_empty());
}
