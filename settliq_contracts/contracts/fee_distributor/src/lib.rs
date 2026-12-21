#![no_std]

#[cfg(test)]
mod admin_tests;
#[cfg(test)]
mod allowlist_event_tests;
mod roster_tests;
mod split_tests;

use soroban_sdk::{contract, contractimpl, contracttype, token, Address, Env, Symbol, Vec};

const BPS_DENOMINATOR: i128 = 10_000;

/// Maximum number of tokens that can be allowed for fee distribution.
pub const MAX_ALLOWED_TOKENS: u32 = 32;

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    Treasury,
    LpAddress,
    LpShareBps,
    Token,
    AllowedCaller,
    AllowedTokens,
    /// Indexed eligibility flag for a token; absent on legacy rosters.
    AllowedToken(Address),
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeDistributedEvent {
    pub token: Address,
    pub treasury_amount: i128,
    pub lp_amount: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferredEvent {
    pub old_admin: Address,
    pub new_admin: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenAllowlistChangedEvent {
    pub token: Address,
    /// "added" or "removed".
    pub action: Symbol,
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
        admin.require_auth();
        assert!(
            !env.storage().instance().has(&DataKey::Admin),
            "already initialized"
        );
        assert!(
            lp_share_bps >= 0 && lp_share_bps <= BPS_DENOMINATOR,
            "invalid lp share"
        );
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Treasury, &treasury);
        env.storage().instance().set(&DataKey::LpAddress, &lp_address);
        env.storage().instance().set(&DataKey::LpShareBps, &lp_share_bps);
        env.storage().instance().set(&DataKey::Token, &fee_token);
        env.storage().instance().set(&DataKey::AllowedCaller, &allowed_caller);
        let mut tokens: Vec<Address> = Vec::new(&env);
        tokens.push_back(fee_token);
        env.storage().instance().set(&DataKey::AllowedTokens, &tokens);
        env.storage()
            .instance()
            .set(&DataKey::AllowedToken(token), &true);
    }

    pub fn distribute(env: Env, caller: Address, token: Address, amount: i128) {
        caller.require_auth();
        let allowed_caller: Address = env.storage().instance().get(&DataKey::AllowedCaller).unwrap();
        assert!(caller == allowed_caller, "unauthorized caller");
        assert!(amount > 0, "amount must be positive");

        assert!(Self::is_allowed_token(&env, &token), "token not allowed");

        let treasury: Address = env.storage().instance().get(&DataKey::Treasury).unwrap();
        let lp_address: Address = env.storage().instance().get(&DataKey::LpAddress).unwrap();
        let lp_share_bps: i128 = env.storage().instance().get(&DataKey::LpShareBps).unwrap();

        let (lp_amount, treasury_amount) = Self::split_amount(amount, lp_share_bps);

        // Fees are held by the distributor contract, so transfers must originate
        // from the contract address rather than the caller.
        let contract_address = env.current_contract_address();
        let token_client = token::Client::new(&env, &token);
        if lp_amount > 0 {
            token_client.transfer(&contract_address, &lp_address, &lp_amount);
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
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        assert!(admin == stored_admin, "unauthorized");
        if Self::is_allowed_token(&env, &token) {
            return;
        }
        let mut allowed: Vec<Address> = env
            .storage()
            .instance()
            .get(&DataKey::AllowedTokens)
            .unwrap_or(Vec::new(&env));
        assert!(
            allowed.len() < MAX_ALLOWED_TOKENS,
            "allowed token limit reached"
        );
        allowed.push_back(token.clone());
        env.storage().instance().set(&DataKey::AllowedTokens, &allowed);
        env.storage()
            .instance()
            .set(&DataKey::AllowedToken(token.clone()), &true);
        Self::publish_allowlist_change(&env, token, "added");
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
            .get(&DataKey::AllowedTokens)
            .unwrap_or(Vec::new(&env));
        let mut updated: Vec<Address> = Vec::new(&env);
        let mut removed = false;
        for t in allowed.iter() {
            if t != token {
                updated.push_back(t);
            } else {
                removed = true;
            }
        }
        if !removed {
            return;
        }
        env.storage().instance().set(&DataKey::AllowedTokens, &updated);
        Self::publish_allowlist_change(&env, token, "removed");
            if t != token {
                updated.push_back(t);
            } else {
                removed = true;
            }
        }
        if !removed {
            return;
        }
        tokens = updated;
        env.storage().instance().set(&Symbol::new(&env, "allowed_tokens"), &tokens);
        Self::publish_allowlist_change(&env, token, "removed");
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

    /// Splits `amount` into `(lp_amount, treasury_amount)` using basis points.
    ///
    /// The amount is decomposed into `whole * BPS_DENOMINATOR + remainder` so
    /// no intermediate product can exceed `i128` for an allowed share. The LP
    /// share is truncated toward zero and the remainder goes to the treasury.
    fn split_amount(amount: i128, lp_share_bps: i128) -> (i128, i128) {
        let whole = amount / BPS_DENOMINATOR;
        let remainder = amount % BPS_DENOMINATOR;
        let lp_from_whole = whole.checked_mul(lp_share_bps).expect("split overflow");
        let lp_from_remainder = remainder
            .checked_mul(lp_share_bps)
            .expect("split overflow")
            / BPS_DENOMINATOR;
        let lp_amount = lp_from_whole
            .checked_add(lp_from_remainder)
            .expect("split overflow");
        let treasury_amount = amount.checked_sub(lp_amount).expect("split underflow");
        (lp_amount, treasury_amount)
    }

    /// Checks token eligibility. Uses the O(1) indexed flag when present and
    /// falls back to the bounded roster for state written before the index
    /// existed. Once a token has an indexed flag, that flag wins.
    fn is_allowed_token(env: &Env, token: &Address) -> bool {
        if let Some(flag) = env
            .storage()
            .instance()
            .get::<_, bool>(&DataKey::AllowedToken(token.clone()))
        {
            return flag;
        }
        env.storage()
            .instance()
            .get::<_, Vec<Address>>(&DataKey::AllowedTokens)
            .map(|tokens| tokens.contains(token))
            .unwrap_or(false)
    }

    fn publish_allowlist_change(env: &Env, token: Address, action: &str) {
        env.events().publish(
            (
                Symbol::new(env, "FEE_DISTRIBUTOR"),
                Symbol::new(env, "token_allowlist_changed"),
            ),
            TokenAllowlistChangedEvent {
                token,
                action: Symbol::new(env, action),
            },
        );
    }
}

#[cfg(test)]
mod admin_tests;

#[cfg(test)]
mod test;
