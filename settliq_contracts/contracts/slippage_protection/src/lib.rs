#![no_std]

mod test;

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, Vec};

const DEFAULT_MAX_SLIPPAGE_BPS: u32 = 100; // 1%
const MAX_PAIR_POLICIES: u32 = 100;

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    MaxSlippageBps,
    PairMaxSlippageBps(Address, Address),
    PairPolicyRoster,
}

#[contracttype]
struct SlippageExceededEvent {
    expected: i128,
    actual: i128,
    max_bps: u32,
}

#[contracttype]
struct MaxSlippageUpdatedEvent {
    old_bps: u32,
    new_bps: u32,
}

#[contracttype]
pub struct PairMaxSlippageUpdatedEvent {
    pub asset_a: Address,
    pub asset_b: Address,
    pub previous_bps: u32,
    pub new_bps: u32,
}

#[contracttype]
pub struct PairMaxSlippageRemovedEvent {
    pub asset_a: Address,
    pub asset_b: Address,
    pub removed_bps: u32,
}

#[contract]
pub struct SlippageProtectionContract;

#[contractimpl]
impl SlippageProtectionContract {
    pub fn __constructor(env: Env, admin: soroban_sdk::Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage()
            .instance()
            .set(&DataKey::MaxSlippageBps, &DEFAULT_MAX_SLIPPAGE_BPS);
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

    pub fn get_admin(env: Env) -> soroban_sdk::Address {
        env.storage().instance().get(&DataKey::Admin).unwrap()
    }

    pub fn transfer_admin(env: Env, caller: Address, new_admin: Address) {
        caller.require_auth();
        Self::require_admin(&env, &caller);
        assert!(new_admin != caller, "new admin must be distinct");
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        env.events().publish(
            ("SLIPPAGE", "admin_transferred"),
            (caller, new_admin),
        );
    }

    fn require_admin(env: &Env, caller: &soroban_sdk::Address) {
        let admin: soroban_sdk::Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if caller != &admin {
            panic!("Not admin");
        }
    }

    fn global_max_slippage(env: &Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::MaxSlippageBps)
            .unwrap_or(DEFAULT_MAX_SLIPPAGE_BPS)
    }

    /// Resolves the effective max slippage for a pair: the per-pair
    /// override when present, otherwise the global default.
    ///
    /// The lookup is commutative: (A, B) and (B, A) resolve to the same entry.
    fn pair_max_slippage(env: &Env, asset_a: &Address, asset_b: &Address) -> u32 {
        let (k1, k2) = Self::canonical_pair(env, asset_a.clone(), asset_b.clone());
        env.storage()
            .instance()
            .get(&DataKey::PairMaxSlippageBps(k1, k2))
            .unwrap_or_else(|| Self::global_max_slippage(env))
    }

    /// Return a canonical (deterministic) ordering of two addresses so that
    /// (A, B) and (B, A) always map to the same storage key.
    ///
    /// Ordering is derived from the XDR byte representation of each address
    /// vi

/* … truncated 1155 chars — edit only what you need near the top … */
