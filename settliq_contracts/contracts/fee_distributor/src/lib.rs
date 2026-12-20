#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, token, Address, Env, Symbol};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferredEvent {
    pub old_admin: Address,
    pub new_admin: Address,
}

#[contract]
pub struct FeeDistributorContract;

#[contractimpl]
impl FeeDistributorContract {
    pub fn initialize(
        env: Env,
        admin: Address,
        treasury: Address,
        lp_address: Address,
        lp_share_bps: i128,
        fee_token: Address,
        allowed_caller: Address,
    ) {
        if env.storage().instance().has(&Symbol::new(&env, "admin")) {
            panic!("already initialized");
        }
        env.storage().instance().set(&Symbol::new(&env, "admin"), &admin);
        env.storage().instance().set(&Symbol::new(&env, "treasury"), &treasury);
        env.storage().instance().set(&Symbol::new(&env, "lp"), &lp_address);
        env.storage().instance().set(&Symbol::new(&env, "lp_share_bps"), &lp_share_bps);
        env.storage().instance().set(&Symbol::new(&env, "allowed_caller"), &allowed_caller);
        env.storage().instance().set(&Symbol::new(&env, "fee_token"), &fee_token);
        env.storage().instance().set(&Symbol::new(&env, "allowed_tokens"), &soroban_sdk::Vec::<Address>::new(&env));
    }

    pub fn transfer_admin(env: Env, old_admin: Address, new_admin: Address) {
        old_admin.require_auth();
        let stored: Address = env.storage().instance().get(&Symbol::new(&env, "admin")).unwrap();
        if stored != old_admin {
            panic!("unauthorized");
        }
        env.storage().instance().set(&Symbol::new(&env, "admin"), &new_admin);
        env.events().publish(
            (Symbol::new(&env, "FEE_DISTRIBUTOR"), Symbol::new(&env, "admin_transferred")),
            (old_admin, new_admin),
        );
    }

    pub fn add_allowed_token(env: Env, admin: Address, token: Address) {
        admin.require_auth();
        let stored: Address = env.storage().instance().get(&Symbol::new(&env, "admin")).unwrap();
        if stored != admin {
            panic!("unauthorized");
        }
        let mut tokens: soroban_sdk::Vec<Address> = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "allowed_tokens"))
            .unwrap();
        if !tokens.contains(&token) {
            tokens.push_back(token);
            env.storage().instance().set(&Symbol::new(&env, "allowed_tokens"), &tokens);
        }
    }

    /// Remove a token from the allowlist.
    ///
    /// Decommissioning workflow: a token may only be removed once its fee
    /// balance held by this contract has been fully distributed (or otherwise
    /// withdrawn) down to zero. Callers must first invoke `distribute` for the
    /// token's full remaining balance; `remove_allowed_token` then rejects any
    /// token that still has a nonzero balance so accrued fees cannot be stranded.
    pub fn remove_allowed_token(env: Env, admin: Address, token: Address) {
        admin.require_auth();
        let stored: Address = env.storage().instance().get(&Symbol::new(&env, "admin")).unwrap();
        if stored != admin {
            panic!("unauthorized");
        }
        let token_client = token::Client::new(&env, &token);
        if token_client.balance(&env.current_contract_address()) > 0 {
            panic!("token has remaining fee balance; distribute before removal");
        }
        let mut tokens: soroban_sdk::Vec<Address> = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "allowed_tokens"))
            .unwrap();
        let mut updated = soroban_sdk::Vec::<Address>::new(&env);
        for t in tokens.iter() {
            if t != token {
                updated.push_back(t);
            }
        }
        tokens = updated;
        env.storage().instance().set(&Symbol::new(&env, "allowed_tokens"), &tokens);
    }

    pub fn distribute(env: Env, caller: Address, token: Address, amount: i128) {
        caller.require_auth();
        let allowed_caller: Address = env.storage().instance().get(&Symbol::new(&env, "allowed_caller")).unwrap();
        if caller != allowed_caller {
            panic!("unauthorized caller");
        }
        let tokens: soroban_sdk::Vec<Address> = env
            .storage()
            .instance()
            .get(&Symbol::new(&env, "allowed_tokens"))
            .unwrap();
        if !tokens.contains(&token) {
            panic!("token not allowed");
        }
        let treasury: Address = env.storage().instance().get(&Symbol::new(&env, "treasury")).unwrap();
        let lp: Address = env.storage().instance().get(&Symbol::new(&env, "lp")).unwrap();
        let lp_share_bps: i128 = env.storage().instance().get(&Symbol::new(&env, "lp_share_bps")).unwrap();

        let lp_amount = amount * lp_share_bps / 10_000;
        let treasury_amount = amount - lp_amount;

        let token_client = token::Client::new(&env, &token);
        if lp_amount > 0 {
            token_client.transfer(&env.current_contract_address(), &lp, &lp_amount);
        }
        if treasury_amount > 0 {
            token_client.transfer(&env.current_contract_address(), &treasury, &treasury_amount);
        }
    }
}

#[cfg(test)]
mod admin_tests;

#[cfg(test)]
mod test;
