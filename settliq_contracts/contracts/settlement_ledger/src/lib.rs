#![no_std]

mod test;

use soroban_sdk::{contract, contractimpl, contracttype, vec, Address, BytesN, Env, String, Vec};

const PAGE_SIZE: u32 = 20;

/// Maximum allowed length (in bytes) for the off-chain fiat reference string.
const MAX_FIAT_REF_LEN: u32 = 128;

/// Maximum allowed length (in bytes) for an explicit settlement asset code.
const MAX_ASSET_CODE_LEN: u32 = 12;

/// Maximum supported decimal precision for a settlement asset.
const MAX_ASSET_DECIMALS: u32 = 18;

/// Canonical default settlement asset code for records without explicit asset
/// metadata (schema v1). All amounts, fees, and net values in canonical records
/// are denominated in Stellar USDC stroops (`10^7` units = 1 USDC).
pub const DEFAULT_ASSET_CODE: &str = "USDC";

/// Canonical default decimal precision for Stellar USDC (7 decimals / stroops).
pub const DEFAULT_ASSET_DECIMALS: u32 = 7;

/// Schema version for legacy/canonical `SettlementRecord` entries that use
/// the default `USDC` (7 decimals) convention.
pub const SCHEMA_VERSION_CANONICAL: u32 = 1;

/// Schema version for `SettlementRecord` entries accompanied by explicit
/// `SettlementAsset` metadata.
pub const SCHEMA_VERSION_EXPLICIT_ASSET: u32 = 2;

/// Number of ledgers below which a persistent entry is considered "close to
/// expiry" and should be bumped. Standard threshold used across the ledger.
const TTL_THRESHOLD: u32 = 100_000;
/// Number of ledgers to extend a persistent entry to when bumping.
const TTL_EXTEND_TO: u32 = 500_000;

// ── types ────────────────────────────────────────────────────────────────────

/// Immutable on-chain settlement record.
///
/// Unless accompanied by an explicit `SettlementAsset` entry (schema v2,
/// queried via `get_settlement_with_asset`), `amount`, `fee`, and `net` are
/// denominated in the canonical ledger asset: `USDC` with `7` decimals
/// (Stellar stroops, `10_000_000` units = 1 USDC).
#[contracttype]
#[derive(Clone, Debug)]
pub struct SettlementRecord {
    pub payment_id: BytesN<32>,
    pub merchant: Address,
    pub amount: i128,     // gross amount paid (in asset base units)
    pub fee: i128,        // platform fee deducted (in asset base units)
    pub net: i128,        // amount remitted to merchant (amount - fee, in asset base units)
    pub timestamp: u64,   // Unix timestamp supplied by the caller (NestJS)
    pub fiat_ref: String, // bank / fiat-rail reference ID
}

/// Asset denomination metadata for interpreting a `SettlementRecord`'s
/// `amount`, `fee`, and `net` fields.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementAsset {
    pub code: String,
    pub decimals: u32,
}

/// Versioned view of a settlement record paired with its asset denomination.
/// `schema_version == 1` indicates a legacy/canonical record using
/// `DEFAULT_ASSET_CODE` (`USDC`) and `DEFAULT_ASSET_DECIMALS` (`7`).
/// `schema_version == 2` indicates a record with explicit per-record asset
/// metadata stored in `DataKey::SettlementAsset`.
#[contracttype]
#[derive(Clone, Debug)]
pub struct SettlementRecordWithAsset {
    pub record: SettlementRecord,
    pub asset: SettlementAsset,
    pub schema_version: u32,
}

/// An append-only correction marker. The original settlement remains readable
/// and auditable; consumers must exclude voided records from financial totals.
#[contracttype]
#[derive(Clone, Debug)]
pub struct SettlementVoid {
    pub payment_id: BytesN<32>,
    pub reason: String,
    pub voided_at: u64,
}

#[contracttype]
enum DataKey {
    Admin,
    /// SettlementRecord keyed by payment_id
    Settlement(BytesN<32>),
    /// Legacy unbounded merchant index. New records use page-sized index
    /// entries instead so appending does not rewrite a merchant's history.
    MerchantIndex(Address),
    /// Vec<BytesN<32>> — one bounded page of payment IDs for a merchant.
    MerchantPage(Address, u32),
    /// Number of settlement IDs stored for a merchant.
    MerchantCount(Address),
    /// Vec<BytesN<32>> — one bounded page of platform-wide settlement IDs.
    /// Replaces the former single unbounded `AllIndex` entry.
    AllPage(u32),
    /// Scalar count of all platform-wide settlements recorded so far.
    TotalCount,
    /// A void marker keyed by the original payment ID; never overwrites it.
    Void(BytesN<32>),
    /// Optional explicit asset denomination keyed by payment ID (schema v2).
    /// Absent for legacy/canonical v1 records, which default to USDC (7 decimals).
    SettlementAsset(BytesN<32>),
}

// ── events ───────────────────────────────────────────────────────────────────

#[contracttype]
struct SettlementRecordedEvent {
    payment_id: BytesN<32>,
    merchant: Address,
    amount: i128,
    fee: i128,
    net: i128,
    fiat_ref: String,
    timestamp: u64,
}

#[contracttype]
struct SettlementVoidedEvent {
    payment_id: BytesN<32>,
    reason: String,
    voided_at: u64,
}

#[contracttype]
struct AdminTransferredEvent {
    old_admin: Address,
    new_admin: Address,
}

// ── contract ─────────────────────────────────────────────────────────────────

#[contract]
pub struct SettlementLedgerContract;

#[contractimpl]
impl SettlementLedgerContract {
    pub fn __constructor(env: Env, admin: Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);
    }

    /// Returns the current administrator address.
    pub fn get_admin(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("admin not set")
    }

    /// Transfers authority to write future immutable settlement records.
    /// The current administrator must authorize the rotation.
    pub fn transfer_admin(env: Env, caller: Address, new_admin: Address) {
        caller.require_auth();
        Self::require_admin(&env, &caller);
        assert!(new_admin != caller, "cannot transfer to self");
        assert!(
            new_admin != env.current_contract_address(),
            "cannot transfer to contract address"
        );
        let old_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("admin not set");
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        env.events().publish(
            ("SETTLEMENT_LEDGER", "admin_transferred"),
            AdminTransferredEvent {
                old_admin,
                new_admin,
            },
        );
    }

    /// Write an immutable settlement record using the canonical denomination
    /// (`USDC`, 7 decimals / Stellar stroops). Admin-only (called by NestJS backend).
    /// Panics if a record for `payment_id` already exists — records are append-only.
    ///
    /// This contract is a trusted-write ledger: it validates that `fee + net`
    /// equals `amount`, but does not query a fee-calculator contract. The
    /// authorized backend is responsible for applying the merchant's configured
    /// fee policy before recording a settlement.
    pub fn record_settlement(
        env: Env,
        caller: Address,
        payment_id: BytesN<32>,
        merchant: Address,
        amount: i128,
        fee: i128,
        net: i128,
        timestamp: u64,
        fiat_ref: String,
    ) {
        Self::write_settlement(
            &env, &caller, payment_id, merchant, amount, fee, net, timestamp, fiat_ref,
        );
    }

    /// Write an immutable settlement record with an explicit asset denomination
    /// (schema v2). Admin-only.
    pub fn record_settlement_with_asset(
        env: Env,
        caller: Address,
        payment_id: BytesN<32>,
        merchant: Address,
        amount: i128,
        fee: i128,
        net: i128,
        timestamp: u64,
        fiat_ref: String,
        asset_code: String,
        decimals: u32,
    ) {
        assert!(asset_code.len() > 0, "asset_code must not be empty");
        assert!(
            asset_code.len() <= MAX_ASSET_CODE_LEN,
            "asset_code exceeds maximum length"
        );
        assert!(
            decimals <= MAX_ASSET_DECIMALS,
            "decimals exceeds maximum supported precision"
        );

        Self::write_settlement(
            &env,
            &caller,
            payment_id.clone(),
            merchant,
            amount,
            fee,
            net,
            timestamp,
            fiat_ref,
        );

        let asset_key = DataKey::SettlementAsset(payment_id);
        let asset = SettlementAsset {
            code: asset_code,
            decimals,
        };
        env.storage().persistent().set(&asset_key, &asset);
        Self::bump_ttl(&env, &asset_key);
    }

    /// Returns the canonical default settlement asset (`USDC`, 7 decimals) used
    /// for v1 records that do not carry explicit per-record asset metadata.
    pub fn get_default_asset(env: Env) -> SettlementAsset {
        SettlementAsset {
            code: String::from_str(&env, DEFAULT_ASSET_CODE),
            decimals: DEFAULT_ASSET_DECIMALS,
        }
    }

    /// Fetch a single settlement record by payment_id. Callable by anyone.
    pub fn get_settlement(env: Env, payment_id: BytesN<32>) -> SettlementRecord {
        let key = DataKey::Settlement(payment_id);
        let record: SettlementRecord = env
            .storage()
            .persistent()
            .get(&key)
            .expect("settlement not found");
        Self::bump_ttl(&env, &key);
        record
    }

    /// Fetch the asset denomination for a recorded settlement. Returns the
    /// explicit `SettlementAsset` for v2 records, or falls back to
    /// `get_default_asset` (`USDC`, 7 decimals) for legacy/canonical v1 records.
    pub fn get_settlement_asset(env: Env, payment_id: BytesN<32>) -> SettlementAsset {
        let settlement_key = DataKey::Settlement(payment_id.clone());
        assert!(
            env.storage().persistent().has(&settlement_key),
            "settlement not found"
        );
        Self::bump_ttl(&env, &settlement_key);

        let asset_key = DataKey::SettlementAsset(payment_id);
        if let Some(asset) = env
            .storage()
            .persistent()
            .get::<DataKey, SettlementAsset>(&asset_key)
        {
            Self::bump_ttl(&env, &asset_key);
            asset
        } else {
            Self::get_default_asset(env)
        }
    }

    /// Fetch a settlement record together with its resolved asset denomination
    /// and schema version (`1` for canonical/legacy records, `2` for records
    /// with explicit asset metadata).
    pub fn get_settlement_with_asset(
        env: Env,
        payment_id: BytesN<32>,
    ) -> SettlementRecordWithAsset {
        let record = Self::get_settlement(env.clone(), payment_id.clone());
        let asset_key = DataKey::SettlementAsset(payment_id);
        if let Some(asset) = env
            .storage()
            .persistent()
            .get::<DataKey, SettlementAsset>(&asset_key)
        {
            Self::bump_ttl(&env, &asset_key);
            SettlementRecordWithAsset {
                record,
                asset,
                schema_version: SCHEMA_VERSION_EXPLICIT_ASSET,
            }
        } else {
            SettlementRecordWithAsset {
                record,
                asset: Self::get_default_asset(env),
                schema_version: SCHEMA_VERSION_CANONICAL,
            }
        }
    }

    /// Number of settlements recorded for a merchant. Returns 0 when the
    /// merchant has no settlements yet.
    pub fn get_merchant_settlement_count(env: Env, merchant: Address) -> u32 {
        let key = DataKey::MerchantCount(merchant);
        let count: u32 = env.storage().persistent().get(&key).unwrap_or(0);
        if count > 0 {
            Self::bump_ttl(&env, &key);
        }
        count
    }

    /// One bounded page of settlement IDs for a merchant. Returns an empty
    /// vector when the page has no entries.
    pub fn get_merchant_settlement_page(env: Env, merchant: Address, page: u32) -> Vec<BytesN<32>> {
        let key = DataKey::MerchantPage(merchant, page);
        let ids: Vec<BytesN<32>> = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| vec![&env]);
        if !ids.is_empty() {
            Self::bump_ttl(&env, &key);
        }
        ids
    }

    /// Total number of settlements recorded platform-wide. Returns 0 when no
    /// settlements have been recorded.
    pub fn get_total_settlement_count(env: Env) -> u32 {
        let key = DataKey::TotalCount;
        let count: u32 = env.storage().persistent().get(&key).unwrap_or(0);
        if count > 0 {
            Self::bump_ttl(&env, &key);
        }
        count
    }

    /// One bounded page of platform-wide settlement IDs. Returns an empty
    /// vector when the page has no entries.
    pub fn get_all_settlement_page(env: Env, page: u32) -> Vec<BytesN<32>> {
        let key = DataKey::AllPage(page);
        let ids: Vec<BytesN<32>> = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| vec![&env]);
        if !ids.is_empty() {
            Self::bump_ttl(&env, &key);
        }
        ids
    }

    /// Returns `true` if the settlement identified by `payment_id` has been
    /// voided, `false` otherwise. Callable by anyone.
    pub fn is_voided(env: Env, payment_id: BytesN<32>) -> bool {
        let key = DataKey::Void(payment_id);
        let exists = env.storage().persistent().has(&key);
        if exists {
            Self::bump_ttl(&env, &key);
        }
        exists
    }

    /// Returns the void details (reason and timestamp) for a settlement, or
    /// `None` if the settlement has not been voided. Callable by anyone.
    pub fn get_void(env: Env, payment_id: BytesN<32>) -> Option<SettlementVoid> {
        let key = DataKey::Void(payment_id);
        let void: Option<SettlementVoid> = env.storage().persistent().get(&key);
        if void.is_some() {
            Self::bump_ttl(&env, &key);
        }
        void
    }

    /// Mark a settlement as voided without mutating the original record.
    /// Admin-only. Panics if the settlement does not exist or is already voided.
    pub fn void_settlement(env: Env, caller: Address, payment_id: BytesN<32>, reason: String) {
        caller.require_auth();
        Self::require_admin(&env, &caller);

        let settlement_key = DataKey::Settlement(payment_id.clone());
        assert!(
            env.storage().persistent().has(&settlement_key),
            "settlement not found"
        );

        let void_key = DataKey::Void(payment_id.clone());
        assert!(
            !env.storage().persistent().has(&void_key),
            "settlement already voided"
        );

        let voided_at = env.ledger().timestamp();
        let void = SettlementVoid {
            payment_id: payment_id.clone(),
            reason: reason.clone(),
            voided_at,
        };
        env.storage().persistent().set(&void_key, &void);
        Self::bump_ttl(&env, &void_key);

        env.events().publish(
            ("SETTLEMENT_LEDGER", "settlement_voided"),
            SettlementVoidedEvent {
                payment_id,
                reason,
                voided_at,
            },
        );
    }

    // ── internal helpers ─────────────────────────────────────────────────────

    fn write_settlement(
        env: &Env,
        caller: &Address,
        payment_id: BytesN<32>,
        merchant: Address,
        amount: i128,
        fee: i128,
        net: i128,
        timestamp: u64,
        fiat_ref: String,
    ) {
        caller.require_auth();
        Self::require_admin(env, caller);

        assert!(amount > 0, "amount must be > 0");
        assert!(fee >= 0, "fee must be >= 0");
        assert!(net >= 0, "net must be >= 0");
        assert!(
            fee.checked_add(net) == Some(amount),
            "fee + net must equal amount"
        );

        // Validate fiat_ref length (issue #292)
        assert!(fiat_ref.len() > 0, "fiat_ref must not be empty");
        assert!(
            fiat_ref.len() <= MAX_FIAT_REF_LEN,
            "fiat_ref exceeds maximum length"
        );

        // Validate timestamp is reasonable (issue #75)
        let current_time = env.ledger().timestamp();
        assert!(timestamp > 0, "timestamp must not be zero");
        assert!(
            timestamp <= current_time,
            "timestamp must not be in the future"
        );
        // Allow timestamps up to 90 days in the past for backdated settlements
        assert!(
            timestamp + (90 * 24 * 60 * 60) >= current_time,
            "timestamp too far in the past (> 90 days)"
        );

        let key = DataKey::Settlement(payment_id.clone());
        assert!(
            !env.storage().persistent().has(&key),
            "settlement already recorded"
        );

        let record = SettlementRecord {
            payment_id: payment_id.clone(),
            merchant: merchant.clone(),
            amount,
            fee,
            net,
            timestamp,
            fiat_ref: fiat_ref.clone(),
        };

        env.storage().persistent().set(&key, &record);
        Self::bump_ttl(env, &key);

        // Append to one bounded page so recording a settlement never rewrites
        // the merchant's full historical index.
        let count_key = DataKey::MerchantCount(merchant.clone());
        let count: u32 = env.storage().persistent().get(&count_key).unwrap_or(0);
        let page = count / PAGE_SIZE;
        let page_key = DataKey::MerchantPage(merchant.clone(), page);
        let mut index: Vec<BytesN<32>> = env
            .storage()
            .persistent()
            .get(&page_key)
            .unwrap_or_else(|| vec![env]);
        index.push_back(payment_id.clone());
        env.storage().persistent().set(&page_key, &index);
        Self::bump_ttl(env, &page_key);
        env.storage().persistent().set(&count_key, &(count + 1));
        Self::bump_ttl(env, &count_key);

        // Append to one bounded platform-wide page so recording a settlement
        // never rewrites the full global index.  Uses the same page-size
        // strategy as the per-merchant index above.
        let total_count_key = DataKey::TotalCount;
        let total_count: u32 = env
            .storage()
            .persistent()
            .get(&total_count_key)
            .unwrap_or(0);
        let all_page = total_count / PAGE_SIZE;
        let all_page_key = DataKey::AllPage(all_page);
        let mut all_index: Vec<BytesN<32>> = env
            .storage()
            .persistent()
            .get(&all_page_key)
            .unwrap_or_else(|| vec![env]);
        all_index.push_back(payment_id.clone());
        env.storage().persistent().set(&all_page_key, &all_index);
        Self::bump_ttl(env, &all_page_key);
        env.storage()
            .persistent()
            .set(&total_count_key, &(total_count + 1));
        Self::bump_ttl(env, &total_count_key);

        env.events().publish(
            ("SETTLEMENT_LEDGER", "settlement_recorded"),
            SettlementRecordedEvent {
                payment_id,
                merchant,
                amount,
                fee,
                net,
                fiat_ref,
                timestamp,
            },
        );
    }

    fn require_admin(env: &Env, caller: &Address) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("admin not set");
        assert!(caller == &admin, "caller is not admin");
    }

    fn bump_ttl(env: &Env, key: &DataKey) {
        env.storage()
            .persistent()
            .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }
}
