#![no_std]

mod test;

use soroban_sdk::{contract, contracterror, contractevent, contractimpl, contracttype, Address, Env, Vec};

const DEFAULT_MAX_SLIPPAGE_BPS: u32 = 100; // 1%
const MAX_PAIR_POLICIES: u32 = 100;

/// Stable, client-facing outcome of a slippage evaluation.
///
/// Observers (simulators, indexers, and off-chain monitors) should call
/// [`SlippageProtectionContract::evaluate_slippage`] or
/// [`SlippageProtectionContract::evaluate_slippage_for_pair`] to obtain this
/// typed result instead of relying on the `SlippageExceededEvent`, which is
/// emitted immediately before the invocation panics and therefore cannot be
/// indexed reliably.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SlippageEvaluation {
    /// Deviation is within the configured tolerance.
    WithinTolerance,
    /// Deviation exceeds the configured tolerance (a slippage failure).
    ToleranceExceeded,
    /// Inputs are invalid (e.g. `expected <= 0`).
    InvalidInput,
}

#[contracterror]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum SlippageError {
    /// Deviation exceeds the configured tolerance.
    SlippageExceeded = 1,
    /// Inputs are invalid (e.g. `expected <= 0`).
    InvalidInput = 2,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlippageExceededEvent {
    pub expected: i128,
    pub actual: i128,
    pub deviation_bps: u32,
    pub max_bps: u32,
}

#[derive(Clone)]
pub enum DataKey {
    Admin,
    MaxSlippageBps,
    PairMaxSlippageBps(Address, Address),
    PairPolicyRoster,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlippageConfig {
    pub max_slippage_bps: u32,
}

#[contract]
pub struct SlippageProtectionContract;

#[contractimpl]
impl SlippageProtectionContract {
    pub fn __constructor(env: Env, admin: Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::MaxSlippage, &100u32);
    }

    /// Reverts if the actual rate deviates from expected by more than max_slippage_bps.
    /// expected and actual are prices in the same unit (e.g. stroops per USDC).
    pub fn check_slippage(env: Env, expected: i128, actual: i128) {
        let max_bps = Self::global_max_slippage(&env);
        Self::assert_within_tolerance(&env, expected, actual, max_bps);
    }

    /// Same as `check_slippage`, but uses the per-pair override for
    /// (asset_a, asset_b) when one has been set, falling back to the
    /// global `MaxSlippageBps` otherwise.
    ///
    /// The pair is unordered: (A, B) and (B, A) resolve to the same override.
    pub fn check_slippage_for_pair(
        env: Env,
        asset_a: soroban_sdk::Address,
        asset_b: soroban_sdk::Address,
        expected: i128,
        actual: i128,
    ) {
        let max_bps = Self::pair_max_slippage(&env, &asset_a, &asset_b);
        Self::assert_within_tolerance(&env, expected, actual, max_bps);
    }

    /// Admin: update the maximum allowed slippage in basis points.
    pub fn set_max_slippage(env: Env, caller: soroban_sdk::Address, bps: u32) {
        caller.require_auth();
        Self::require_admin(&env, &caller);
        if bps > 10_000 {
            panic!("bps must be <= 10000");
        }

        let old_bps = Self::global_max_slippage(&env);
        env.storage().instance().set(&DataKey::MaxSlippageBps, &bps);

        env.events().publish(
            ("SLIPPAGE_PROTECTION", "max_slippage_set"),
            MaxSlippageUpdatedEvent {
                old_bps,
                new_bps: bps,
            },
        );
    }

    /// Admin: set a per-pair override for the maximum allowed slippage in
    /// basis points. The pair is unordered: setting slippage for (A, B) is
    /// identical to setting it for (B, A), and lookups always resolve to the
    /// same entry regardless of argument order.
    ///
    /// The number of distinct pair overrides is bounded by `MAX_PAIR_POLICIES`.
    /// Updating an existing pair at capacity is allowed; adding a new pair
    /// beyond the limit panics.
    ///
    /// Emits a `PairMaxSlippageUpdatedEvent` on topic
    /// `("SLIPPAGE", "pair_max_slippage_updated")` containing the asset pair
    /// and the previous and new bps values, enabling off-chain indexers and
    /// monitoring tools to audit every per-pair override change.
    pub fn set_pair_max_slippage(
        env: Env,
        caller: soroban_sdk::Address,
        asset_a: soroban_sdk::Address,
        asset_b: soroban_sdk::Address,
        bps: u32,
    ) {
        caller.require_auth();
        Self::require_admin(&env, &caller);
        if bps > 10_000 {
            panic!("bps must be <= 10000");
        }
        assert!(
            asset_a != asset_b,
            "asset_a and asset_b must be distinct"
        );
        let (k1, k2) = Self::canonical_pair(&env, asset_a.clone(), asset_b.clone());
        let key = DataKey::PairMaxSlippageBps(k1.clone(), k2.clone());

        // Read the previous value (falls back to global default when no
        // override has been stored yet) so the event carries an accurate diff.
        let existing: Option<u32> = env.storage().instance().get(&key);
        let previous_bps: u32 = existing.unwrap_or_else(|| Self::global_max_slippage(&env));

        if existing.is_none() {
            let mut roster: Vec<(Address, Address)> = env
                .storage()
                .instance()
                .get(&DataKey::PairPolicyRoster)
                .unwrap_or_else(|| Vec::new(&env));
            assert!(
                roster.len() < MAX_PAIR_POLICIES,
                "pair policy roster limit reached"
            );
            roster.push_back((k1.clone(), k2.clone()));
            env.storage()
                .instance()
                .set(&DataKey::PairPolicyRoster, &roster);
        }

        env.storage().instance().set(&key, &bps);

        env.events().publish(
            ("SLIPPAGE", "pair_max_slippage_updated"),
            PairMaxSlippageUpdatedEvent {
                asset_a,
                asset_b,
                previous_bps,
                new_bps: bps,
            },
        );
    }

    /// Admin-only: remove a per-pair slippage override to restore the pair to the global default.
    /// Returns `Some(bps)` with the removed override value when one existed, or
    /// `None` when no override was set for the pair (no panic, no event emitted).
    pub fn remove_pair_max_slippage(
        env: Env,
        caller: soroban_sdk::Address,
        asset_a: soroban_sdk::Address,
        asset_b: soroban_sdk::Address,
    ) -> Option<u32> {
        caller.require_auth();
        Self::require_admin(&env, &caller);
        let (k1, k2) = Self::canonical_pair(&env, asset_a.clone(), asset_b.clone());

        let key = DataKey::PairMaxSlippageBps(k1.clone(), k2.clone());
        let removed_bps: Option<u32> = env.storage().instance().get(&key);

        let removed_bps = match removed_bps {
            Some(bps) => bps,
            None => return None,
        };

        env.storage().instance().remove(&key);

        // Drop the pair from the roster so capacity is reclaimed.
        let roster: Vec<(Address, Address)> = env
            .storage()
            .instance()
            .get(&DataKey::PairPolicyRoster)
            .unwrap_or_else(|| Vec::new(&env));
        let mut updated: Vec<(Address, Address)> = Vec::new(&env);
        for entry in roster.iter() {
            if entry.0 != k1 || entry.1 != k2 {
                updated.push_back(entry);
            }
        }
        env.storage()
            .instance()
            .set(&DataKey::PairPolicyRoster, &updated);

        env.events().publish(
            ("SLIPPAGE", "pair_max_slippage_removed"),
            PairMaxSlippageRemovedEvent {
                asset_a,
                asset_b,
                removed_bps,
            },
        );

        Some(removed_bps)
    }

    pub fn get_max_slippage(env: Env) -> u32 {
        Self::global_max_slippage(&env)
    }

    /// Returns the effective max slippage (bps) for the given pair: the
    /// per-pair override if one exists, otherwise the global default.
    pub fn get_pair_max_slippage(
        env: Env,
        asset_a: soroban_sdk::Address,
        asset_b: soroban_sdk::Address,
    ) -> u32 {
        Self::pair_max_slippage(&env, &asset_a, &asset_b)
    }

    /// Returns the explicitly configured per-pair override (bps) for the given
    /// pair, or `None` when the pair inherits the global default.
    ///
    /// Unlike `get_pair_max_slippage`, this distinguishes an explicit override
    /// that happens to equal the current global default from an inherited
    /// default. The pair is unordered: (A, B) and (B, A) resolve to the same
    /// entry.
    pub fn get_pair_max_slippage_override(
        env: Env,
        asset_a: soroban_sdk::Address,
        asset_b: soroban_sdk::Address,
    ) -> Option<u32> {
        let (k1, k2) = Self::canonical_pair(&env, asset_a, asset_b);
        env.storage()
            .instance()
            .get(&DataKey::PairMaxSlippageBps(k1, k2))
    }

    pub fn get_admin(env: Env) -> soroban_sdk::Address {
        env.storage().instance().get(&DataKey::Admin).unwrap()
    }

    pub fn get_max_slippage(env: Env) -> u32 {
        env.storage().instance().get(&DataKey::MaxSlippage).unwrap_or(100)
    }

    pub fn set_max_slippage(env: Env, admin: Address, bps: u32) {
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("Not admin");
        }
        if bps > 10_000 {
            panic!("bps must be <= 10000");
        }
        env.storage().instance().set(&DataKey::MaxSlippage, &bps);
    }

    pub fn set_pair_max_slippage(env: Env, admin: Address, token_a: Address, token_b: Address, bps: u32) {
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("Not admin");
        }
        if bps > 10_000 {
            panic!("bps must be <= 10000");
        }
        let key = DataKey::PairMaxSlippage(Self::pair_key(&token_a, &token_b));
        env.storage().persistent().set(&key, &bps);
    }

    pub fn get_pair_max_slippage(env: Env, token_a: Address, token_b: Address) -> u32 {
        let key = DataKey::PairMaxSlippage(Self::pair_key(&token_a, &token_b));
        env.storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| Self::get_max_slippage(env))
    }

    /// Read-only evaluation of slippage against the global tolerance.
    ///
    /// Returns a typed [`SlippageEvaluation`] so simulators and observers can
    /// distinguish a tolerance failure from invalid inputs without depending on
    /// the event emitted immediately before a panic.
    pub fn evaluate_slippage(env: Env, expected: i128, actual: i128) -> SlippageEvaluation {
        let max_bps = Self::get_max_slippage(env);
        Self::evaluate(expected, actual, max_bps)
    }

    /// Read-only evaluation of slippage against the per-pair tolerance (falling
    /// back to the global tolerance when no override is configured).
    pub fn evaluate_slippage_for_pair(
        env: Env,
        token_a: Address,
        token_b: Address,
        expected: i128,
        actual: i128,
    ) -> SlippageEvaluation {
        let max_bps = Self::get_pair_max_slippage(env, token_a, token_b);
        Self::evaluate(expected, actual, max_bps)
    }

    pub fn check_slippage(env: Env, expected: i128, actual: i128) {
        let max_bps = Self::get_max_slippage(env);
        Self::enforce(&env, expected, actual, max_bps);
    }

    pub fn check_slippage_for_pair(
        env: Env,
        token_a: Address,
        token_b: Address,
        expected: i128,
        actual: i128,
    ) {
        let max_bps = Self::get_pair_max_slippage(env, token_a, token_b);
        Self::enforce(&env, expected, actual, max_bps);
    }

    fn evaluate(expected: i128, actual: i128, max_bps: u32) -> SlippageEvaluation {
        if expected <= 0 {
            return SlippageEvaluation::InvalidInput;
        }
        // Favorable price improvement (actual >= expected) is never slippage.
        if actual >= expected {
            return SlippageEvaluation::WithinTolerance;
        }
        let deviation_bps = Self::deviation_bps(expected, actual);
        if deviation_bps > max_bps {
            SlippageEvaluation::ToleranceExceeded
        } else {
            SlippageEvaluation::WithinTolerance
        }
    }

    fn enforce(env: &Env, expected: i128, actual: i128, max_bps: u32) {
        if expected <= 0 {
            panic!("expected must be > 0");
        }
        if actual >= expected {
            return;
        }
        let deviation_bps = Self::deviation_bps(expected, actual);
        if deviation_bps > max_bps {
            SlippageExceededEvent {
                expected,
                actual,
                deviation_bps,
                max_bps,
            }
            .publish(env);
            panic!("SlippageExceeded");
        }
    }

    fn deviation_bps(expected: i128, actual: i128) -> u32 {
        let diff = expected - actual;
        // diff * 10_000 / expected, rounded down.
        ((diff * 10_000) / expected) as u32
    }

    /// Return a canonical (deterministic) ordering of two addresses so that
    /// (A, B) and (B, A) always map to the same storage key.
    ///
    /// Ordering is derived from the XDR byte representation of each address
    /// Return a canonical (deterministic) ordering of two addresses so that
    /// (A, B) and (B, A) always map to the same storage key.
    ///
    /// Ordering is derived from the XDR byte representation of each address
    /// via `to_xdr`, which is stable across builds and platforms.
    fn pair_key(token_a: &Address, token_b: &Address) -> (Address, Address) {
        if token_a.to_xdr(env) <= token_b.to_xdr(env) {
            (token_a.clone(), token_b.clone())
        } else {
            (token_b.clone(), token_a.clone())
        }
    }
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    Admin,
    MaxSlippage,
    PairMaxSlippage((Address, Address)),
}
