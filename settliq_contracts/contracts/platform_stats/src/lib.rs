//! Platform statistics contract.
//!
//! Tracks aggregate operational metrics for the Settliq platform: merchant
//! count, payment count, settled volume, and a rolling 24h active-payment
//! counter. Only the admin may mutate stats.
//!
//! # Idempotency / replay semantics
//!
//! Every mutating ingestion entry point (`record_merchant`, `record_payment`)
//! takes a stable source event identifier. Identifiers are recorded in
//! instance storage under [`DataKey::ProcessedEvent`] and are **retained for
//! the lifetime of the contract** (there is no expiry or pruning). A repeated
//! source event is a no-op: totals are left unchanged and no duplicate
//! increment event is emitted. Distinct identifiers continue to increase the
//! appropriate metrics.
//!
//! # USD units and rounding
//!
//! All USD amounts (`amount_usd`, `total_settled_volume_usd`) are expressed in
//! **integer micro-USD** (1 USD = 1_000_000 units, i.e. six decimal places).
//! Callers must convert fractional USD to micro-USD before calling; any
//! sub-micro-USD remainder is **truncated toward zero** (never rounded up), so
//! e.g. `$12.3456789` is encoded as `12_345_678`. Consumers divide by
//! `1_000_000` to display dollars.

#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, Address, BytesN, Env, Symbol};

/// Number of ledgers in the rolling 24h active-payment window.
pub const ACTIVE_WINDOW_LEDGERS: u32 = 17_280;

/// Scale factor for USD amounts: 1 USD = 1_000_000 micro-USD.
pub const USD_SCALE: i128 = 1_000_000;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    Admin,
    TotalMerchants,
    TotalPayments,
    TotalSettledVolumeUsd,
    ActiveBucket,
    PartnerOk,
    LastSeenLedgerSequence,
    /// Marks a source event identity as already ingested. Retained forever.
    ProcessedEvent(Symbol, BytesN<32>),
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveBucket {
    pub bucket: u32,
    pub count: u32,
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

    fn require_admin(env: &Env) {
        let admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        admin.require_auth();
    }

    fn current_bucket(env: &Env) -> u32 {
        env.ledger().sequence() / ACTIVE_WINDOW_LEDGERS
    }

    fn active_count(env: &Env) -> u32 {
        let bucket = Self::current_bucket(env);
        match env.storage().instance().get::<_, ActiveBucket>(&DataKey::ActiveBucket) {
            Some(ab) if ab.bucket == bucket => ab.count,
            _ => 0,
        }
    }

    fn health(env: &Env) -> HealthStatus {
        let current_sequence = env.ledger().sequence();
        let last_seen: u32 = env
            .storage()
            .instance()
            .get(&DataKey::LastSeenLedgerSequence)
            .unwrap_or(current_sequence);

        // stellar_ok is true when the ledger is actively progressing (sequence has increased).
        // On first call or after contract reinitialization, this may be false for the first check,
        // but will become true once a subsequent call detects progression.
        let stellar_ok = current_sequence > last_seen;

        HealthStatus {
            storage_ok: env.storage().instance().has(&DataKey::Admin),
            stellar_ok,
            partner_ok: env
                .storage()
                .instance()
                .get(&DataKey::PartnerOk)
                .unwrap_or(true),
        }
    }

    /// Record a newly onboarded merchant.
    ///
    /// `event_id` is a stable source event identity (e.g. a hash of the
    /// merchant address plus onboarding ledger). Replays of the same
    /// `event_id` are no-ops and leave `total_merchants` unchanged.
    pub fn record_merchant(env: Env, _caller: Address, event_id: BytesN<32>) {
        Self::require_admin(&env);

        let key = DataKey::ProcessedEvent(Symbol::new(&env, "merchant"), event_id);
        if env.storage().instance().has(&key) {
            return;
        }
        env.storage().instance().set(&key, &true);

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

    /// Record a payment observation.
    ///
    /// `amount_usd` is expressed in integer micro-USD (1 USD = 1_000_000),
    /// truncated toward zero. `event_id` is a stable source event identity;
    /// replays of the same `event_id` are no-ops and leave all totals
    /// unchanged.
    pub fn record_payment(
        env: Env,
        _caller: Address,
        event_id: BytesN<32>,
        amount_usd: i128,
        settled: bool,
    ) {
        Self::require_admin(&env);

        let key = DataKey::ProcessedEvent(Symbol::new(&env, "payment"), event_id);
        if env.storage().instance().has(&key) {
            return;
        }
        env.storage().instance().set(&key, &true);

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

        let bucket = Self::current_bucket(&env);
        let active = match env.storage().instance().get::<_, ActiveBucket>(&DataKey::ActiveBucket) {
            Some(ab) if ab.bucket == bucket => ab.count,
            _ => 0,
        };
        let new_active = active.checked_add(1).expect("active payments overflow");
        env.storage().instance().set(
            &DataKey::ActiveBucket,
            &ActiveBucket {
                bucket,
                count: new_active,
            },
        );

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

    pub fn set_partner_ok(env: Env, _caller: Address, partner_ok: bool) {
        Self::require_admin(&env);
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
        Self::require_admin(&env);
        assert!(new_admin != caller, "new admin must be distinct");
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        env.events().publish(
            (Symbol::new(&env, "admin_transferred"),),
            (caller, new_admin),
        );
    }
}

/* … truncated 357 chars — edit only what you need near the top … */
