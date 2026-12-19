//! Platform statistics contract.
//!
//! Tracks aggregate operational metrics for the Settliq platform: merchant
//! count, payment count, settled volume, and a rolling 24h active-payment
//! counter. Only the admin may mutate stats.

#![no_std]

#[cfg(test)]
mod test;

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, Symbol, Vec};

/// Number of ledgers in the rolling 24h active-payment window.
pub const ACTIVE_WINDOW_LEDGERS: u32 = 17_280;
/// Number of sub-buckets in the rolling 24h window (one per hour).
pub const ACTIVE_WINDOW_SLOTS: u32 = 24;
/// Ledgers per sub-bucket (720 ledgers ≈ 1 hour).
pub const ACTIVE_SLOT_LEDGERS: u32 = ACTIVE_WINDOW_LEDGERS / ACTIVE_WINDOW_SLOTS;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    Admin,
    TotalMerchants,
    TotalPayments,
    TotalSettledVolumeUsd,
    ActiveWindow,
    PartnerOk,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveWindow {
    pub last_slot: u32,
    pub counts: Vec<u32>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HealthStatus {
    pub storage_ok: bool,
    pub stellar_ok: bool,
    pub partner_ok: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlatformStats {
    pub total_merchants: u32,
    pub total_payments: u32,
    pub total_settled_volume_usd: i128,
    pub active_payments_24h: u32,
    pub health: HealthStatus,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantRecordedEvent {
    pub total_merchants: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRecordedEvent {
    pub amount_usd: i128,
    pub settled: bool,
    pub total_payments: u32,
    pub total_settled_volume_usd: i128,
    pub active_payments_24h: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PartnerHealthUpdatedEvent {
    pub partner_ok: bool,
}

#[contract]
pub struct PlatformStatsContract;

#[contractimpl]
impl PlatformStatsContract {
    pub fn __constructor(env: Env, admin: Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::TotalMerchants, &0u32);
        env.storage().instance().set(&DataKey::TotalPayments, &0u32);
        env.storage()
            .instance()
            .set(&DataKey::TotalSettledVolumeUsd, &0i128);
        env.storage().instance().set(&DataKey::PartnerOk, &true);
    }

    fn require_admin(env: &Env, caller: &Address) {
        let admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if caller != &admin {
            panic!("not admin");
        }
        caller.require_auth();
    }

    fn current_slot(env: &Env) -> u32 {
        env.ledger().sequence() / ACTIVE_SLOT_LEDGERS
    }

    fn empty_window(env: &Env, slot: u32) -> ActiveWindow {
        let mut counts = Vec::new(env);
        for _ in 0..ACTIVE_WINDOW_SLOTS {
            counts.push_back(0u32);
        }
        ActiveWindow {
            last_slot: slot,
            counts,
        }
    }

    fn expire_slots(win: &mut ActiveWindow, current_slot: u32) {
        let elapsed = current_slot.saturating_sub(win.last_slot);
        if elapsed >= ACTIVE_WINDOW_SLOTS {
            for i in 0..ACTIVE_WINDOW_SLOTS {
                win.counts.set(i, 0u32);
            }
        } else if elapsed > 0 {
            for offset in 1..=elapsed {
                let idx = (win.last_slot + offset) % ACTIVE_WINDOW_SLOTS;
                win.counts.set(idx, 0u32);
            }
        }
        win.last_slot = current_slot;
    }

    fn sum_window(win: &ActiveWindow) -> u32 {
        let mut total: u32 = 0;
        for c in win.counts.iter() {
            total = total.checked_add(c).expect("active payments overflow");
        }
        total
    }

    fn active_count(env: &Env) -> u32 {
        let slot = Self::current_slot(env);
        match env
            .storage()
            .instance()
            .get::<_, ActiveWindow>(&DataKey::ActiveWindow)
        {
            Some(mut win) => {
                Self::expire_slots(&mut win, slot);
                Self::sum_window(&win)
            }
            None => 0,
        }
    }

    fn health(env: &Env) -> HealthStatus {
        let partner_ok: bool = env
            .storage()
            .instance()
            .get(&DataKey::PartnerOk)
            .unwrap_or(true);

        HealthStatus {
            storage_ok: true,
            stellar_ok: true,
            partner_ok,
        }
    }

    pub fn record_merchant(env: Env, caller: Address) {
        Self::require_admin(&env, &caller);
        let tm: u32 = env.storage().instance().get(&DataKey::TotalMerchants).unwrap();
        let new_total = tm.checked_add(1).expect("total merchants overflow");
        env.storage().instance().set(&DataKey::TotalMerchants, &new_total);

        env.events().publish(
            (Symbol::new(&env, "merchant"),),
            MerchantRecordedEvent {
                total_merchants: new_total,
            },
        );
    }

    pub fn record_payment(env: Env, caller: Address, amount_usd: i128, settled: bool) {
        Self::require_admin(&env, &caller);

        let old_total_payments: u32 = env
            .storage()
            .instance()
            .get(&DataKey::TotalPayments)
            .unwrap_or(0);
        let new_total_payments = old_total_payments
            .checked_add(1)
            .expect("total payments overflow");
        env.storage()
            .instance()
            .set(&DataKey::TotalPayments, &new_total_payments);

        let mut new_volume: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalSettledVolumeUsd)
            .unwrap_or(0);
        if settled {
            new_volume = new_volume.checked_add(amount_usd).expect("volume overflow");
            env.storage()
                .instance()
                .set(&DataKey::TotalSettledVolumeUsd, &new_volume);
        }

        let slot = Self::current_slot(&env);
        let mut win = env
            .storage()
            .instance()
            .get::<_, ActiveWindow>(&DataKey::ActiveWindow)
            .unwrap_or_else(|| Self::empty_window(&env, slot));
        Self::expire_slots(&mut win, slot);
        let idx = slot % ACTIVE_WINDOW_SLOTS;
        let current = win.counts.get(idx).unwrap_or(0);
        let updated_slot = current.checked_add(1).expect("active payments overflow");
        win.counts.set(idx, updated_slot);
        env.storage().instance().set(&DataKey::ActiveWindow, &win);
        let new_active = Self::sum_window(&win);

        env.events().publish(
            (Symbol::new(&env, "payment"),),
            PaymentRecordedEvent {
                amount_usd,
                settled,
                total_payments: new_total_payments,
                total_settled_volume_usd: new_volume,
                active_payments_24h: new_active,
            },
        );
    }

    pub fn set_partner_ok(env: Env, caller: Address, partner_ok: bool) {
        Self::require_admin(&env, &caller);
        env.storage().instance().set(&DataKey::PartnerOk, &partner_ok);
        env.events().publish(
            (Symbol::new(&env, "partner"),),
            PartnerHealthUpdatedEvent { partner_ok },
        );
    }

    pub fn stats(env: Env) -> PlatformStats {
        let total_merchants: u32 = env
            .storage()
            .instance()
            .get(&DataKey::TotalMerchants)
            .unwrap_or(0);
        let total_payments: u32 = env
            .storage()
            .instance()
            .get(&DataKey::TotalPayments)
            .unwrap_or(0);
        let total_settled_volume_usd: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalSettledVolumeUsd)
            .unwrap_or(0);

        PlatformStats {
            total_merchants,
            total_payments,
            total_settled_volume_usd,
            active_payments_24h: Self::active_count(&env),
            health: Self::health(&env),
        }
    }

    pub fn get_admin(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Admin).unwrap()
    }

    pub fn transfer_admin(env: Env, caller: Address, new_admin: Address) {
        let stored: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if stored != caller {
            panic!("not admin");
        }
        caller.require_auth();
        assert!(new_admin != caller, "new admin must be distinct");
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        env.events().publish(
            ("PLATFORM_STATS", "admin_transferred"),
            (caller, new_admin),
        );
    }
}
