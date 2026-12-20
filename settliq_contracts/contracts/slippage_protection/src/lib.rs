#![no_std]

use soroban_sdk::{contract, contracterror, contractevent, contractimpl, contracttype, Address, Env};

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

    pub fn get_admin(env: Env) -> Address {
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

    fn pair_key(token_a: &Address, token_b: &Address) -> (Address, Address) {
        if token_a <= token_b {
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
