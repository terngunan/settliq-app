#![no_std]

mod test;

use soroban_sdk::{
    contract, contractclient, contractimpl, contracttype, vec, xdr::ToXdr, Address, Bytes, BytesN,
    Env, String, Vec,
};

const DEFAULT_MAX_BATCH_SIZE: u32 = 20;
const MAX_BATCH_CEILING: u32 = 100;
const MAX_MEMO_LEN: u32 = 128;

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    MinAmount,
    MaxAmount,
    MaxBatchSize,
    /// Optional aggregate cap (stroops) for total amount of a single batch.
    /// When unset, no aggregate limit is enforced.
    MaxBatchTotal,
    Counter,
    RegistryContract,
    Payment(BytesN<32>),
    /// Merchant-scoped idempotency record for batch requests.
    BatchRequest(Address, BytesN<32>),
}

/// A single payment input in the batch.
#[contracttype]
#[derive(Clone, Debug)]
pub struct PaymentInput {
    /// Amount in stroops (must be > 0).
    pub amount: i128,
    /// Non-empty human-readable memo for the payment.
    pub memo: String,
    /// Optional customer Stellar address.
    pub customer: Option<Address>,
}

/// The result record for each created payment.
#[contracttype]
#[derive(Clone, Debug)]
pub struct PaymentRecord {
    /// Unique payment ID (32-byte hash derived from merchant, a per-contract
    /// counter, and the payment's contents — see issue #1024).
    pub id: BytesN<32>,
    pub amount: i128,
    pub memo: String,
    pub merchant: Address,
    pub customer: Option<Address>,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct BatchCreatedEvent {
    pub batch_id: BytesN<32>,
    pub merchant: Address,
    pub count: u32,
    pub payment_ids: Vec<BytesN<32>>,
}

/// Thin client interface for the MerchantRegistry contract.
#[contractclient(name = "MerchantRegistryClient")]
#[allow(dead_code)]
trait MerchantRegistry {
    fn is_approved(env: Env, merchant: Address) -> bool;
}

#[contract]
pub struct BatchPaymentContract;

#[contractimpl]
impl BatchPaymentContract {
    /// Atomic constructor: initializes admin and amount limits at deployment
    /// time, eliminating the front-running window that existed with the
    /// previous two-step `init()` approach (issue #57).
    pub fn __constructor(env: Env, admin: Address, min_amount: i128, max_amount: i128) {
        if min_amount <= 0 {
            panic!("min amount must be > 0");
        }
        if min_amount > max_amount {
            panic!("min amount must be <= max amount");
        }

        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage()
            .instance()
            .set(&DataKey::MinAmount, &min_amount);
        env.storage()
            .instance()
            .set(&DataKey::MaxAmount, &max_amount);
        env.storage()
            .instance()
            .set(&DataKey::MaxBatchSize, &DEFAULT_MAX_BATCH_SIZE);
        env.storage().instance().set(&DataKey::Counter, &0u64);
    }

    /// Return the active administrator address.
    pub fn get_admin(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .unwrap_or_else(|| panic!("contract not initialized"))
    }

    /// Rotate the administrator key. Admin-only.
    pub fn transfer_admin(env: Env, caller: Address, new_admin: Address) {
        caller.require_auth();

        let current_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .unwrap_or_else(|| panic!("contract not initialized"));
        if caller != current_admin {
            panic!("not admin");
        }
        if caller == new_admin {
            panic!("cannot transfer to self");
        }

        env.storage().instance().set(&DataKey::Admin, &new_admin);
        env.events().publish(
            (
                soroban_sdk::Symbol::new(&env, "BATCH"),
                soroban_sdk::Symbol::new(&env, "admin_transferred"),
            ),
            (caller, new_admin),
        );
    }

    /// Update payment amount limits. Admin-only.
    pub fn set_limits(env: Env, min_amount: i128, max_amount: i128) {
        if min_amount <= 0 {
            panic!("min amount must be > 0");
        }
        if min_amount > max_amount {
            panic!("min amount must be <= max amount");
        }

        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .unwrap_or_else(|| panic!("contract not initialized"));
        admin.require_auth();

        env.storage()
            .instance()
            .set(&DataKey::MinAmount, &min_amount);
        env.storage()
            .instance()
            .set(&DataKey::MaxAmount, &max_amount);
        env.events().publish(
            (soroban_sdk::Symbol::new(&env, "LimitsUpdated"),),
            (min_amount, max_amount),
        );
    }

    /// Update the maximum batch size. Admin-only.
    pub fn set_max_batch_size(env: Env, new_max: u32) {
        if new_max == 0 || new_max > MAX_BATCH_CEILING {
            panic!("max batch size out of range");
        }

        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .unwrap_or_else(|| panic!("contract not initialized"));
        admin.require_auth();

        env.storage()
            .instance()
            .set(&DataKey::MaxBatchSize, &new_max);
        env.events().publish(
            (soroban_sdk::Symbol::new(&env, "MaxBatchSizeUpdated"),),
            (new_max,),
        );
    }

    /// Set or clear the optional aggregate batch total cap (stroops). Admin-only.
    ///
    /// `None` disables the aggregate cap. When set, the sum of all payment
    /// amounts in a batch must be <= `max_total`. Units are stroops, the same
    /// unit as individual payment amounts.
    pub fn set_max_batch_total(env: Env, max_total: Option<i128>) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .unwrap_or_else(|| panic!("contract not initialized"));
        admin.require_auth();

        match max_total {
            Some(limit) => {
                if limit <= 0 {
                    panic!("max batch total must be > 0");
                }
                env.storage().instance().set(&DataKey::MaxBatchTotal, &limit);
            }
            None => {
                env.storage().instance().remove(&DataKey::MaxBatchTotal);
            }
        }

        env.events().publish(
            (soroban_sdk::Symbol::new(&env, "MaxBatchTotalUpdated"),),
            (max_total,),
        );
    }

    /// Return the configured aggregate batch total cap (stroops), if any.
    pub fn get_max_batch_total(env: Env) -> Option<i128> {
        env.storage().instance().get(&DataKey::MaxBatchTotal)
    }

    /// Create up to max_batch_size payments atomically in a single contract invocation.
    ///
    /// `request_id` is a merchant-scoped idempotency key. Submitting the same
    /// `(merchant, request_id)` with an identical payload returns the original
    /// payment IDs without creating new records or emitting events. Reusing the
    /// same `request_id` with a different payload panics with
    /// "batch request id conflict: payload mismatch".
    ///
    /// Validates every input before any state is written — if any item is
    /// invalid the entire batch reverts. Emits a `PaymentCreated` event for
    /// each created payment, matching the NestJS service event log.
    ///
    /// Returns a `Vec<BytesN<32>>` of the created payment IDs.
    pub fn create_batch(
        env: Env,
        merchant: Address,
        request_id: BytesN<32>,
        payments: Vec<PaymentInput>,
    ) -> Vec<BytesN<32>> {
        merchant.require_auth();

        // Gate on merchant registry when one is configured.
        if let Some(registry_addr) = env
            .storage()
            .instance()
            .get::<DataKey, Address>(&DataKey::RegistryContract)
        {
            let registry_client = MerchantRegistryClient::new(&env, &registry_addr);
            if !registry_client.is_approved(&merchant) {
                panic!("merchant is not approved in the registry");
            }
        }

        let min_amount: i128 = env
            .storage()
            .instance()
            .get(&DataKey::MinAmount)
            .unwrap_or_else(|| panic!("contract not initialized"));
        let max_amount: i128 = env
            .storage()
            .instance()
            .get(&DataKey::MaxAmount)
            .unwrap_or_else(|| panic!("contract not initialized"));
        let max_batch_size: u32 = env
            .storage()
            .instance()
            .get(&DataKey::MaxBatchSize)
            .unwrap_or(DEFAULT_MAX_BATCH_SIZE);
        let max_batch_total: Option<i128> = env.storage().instance().get(&DataKey::MaxBatchTotal);

        let count = payments.len();
        if count == 0 {
            panic!("batch must contain at least one payment");
        }
        if count > max_batch_size {
            panic!("batch exceeds maximum of {} payments", max_batch_size);
        }

        // ── Validation pass (all items checked before any state write) ────────
        let mut total: i128 = 0;
        for i in 0..count {
            let item = payments.get(i).unwrap();
            if item.amount < min_amount || item.amount > max_amount {
                panic!("payment amount outside configured limits");
            }
            if item.memo.len() == 0 {
                panic!("payment at index {}: memo must not be empty", i);
            }
            if item.memo.len() > MAX_MEMO_LEN {
                panic!("payment at index {}: memo exceeds maximum length", i);
            }
            total = total
                .checked_add(item.amount)
                .unwrap_or_else(|| panic!("batch total overflow"));
        }
        if let Some(limit) = max_batch_total {
            if total > limit {
                panic!("batch total exceeds configured aggregate limit");
            }
        }

        // Idempotency: merchant-scoped request identity bound to payload.
        let payload_hash = Self::payload_hash(&env, &merchant, &payments);
        let request_key = DataKey::BatchRequest(merchant.clone(), request_id.clone());
        if let Some(existing) = env
            .storage()
            .persistent()
            .get::<DataKey, BatchRequestRecord>(&request_key)
        {
            if existing.payload_hash == payload_hash {
                return existing.payment_ids;
            }
            panic!("batch request id conflict: payload mismatch");
        }

        // ── Creation pass ─────────────────────────────────────────────────────
        let mut payment_ids: Vec<BytesN<32>> = vec![&env];
        let mut counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Counter)
            .unwrap_or(0u64);

        for i in 0..count {
            let item = payments.get(i).unwrap();

            let new_counter = counter + i as u64;
            let mut seed_bytes = Bytes::new(&env);
            seed_bytes.extend_from_array(&(env.ledger().sequence() as u64).to_be_bytes());
            seed_bytes.extend_from_array(&new_counter.to_be_bytes());
            seed_bytes.append(&merchant.clone().to_xdr(&env));
            let memo = item.memo.clone();
            let customer = item.customer.clone();
            seed_bytes.extend_from_array(&item.amount.to_be_bytes());
            seed_bytes.append(&item.memo.clone().to_xdr(&env));
            seed_bytes.append(&item.customer.clone().to_xdr(&env));

            let id_bytes: BytesN<32> = env.crypto().sha256(&seed_bytes).into();

            let record = PaymentRecord {
                id: id_bytes.clone(),
                amount: item.amount,
                memo: item.memo.clone(),
                merchant: merchant.clone(),
                customer: item.customer.clone(),
            };
            env.storage()
                .persistent()
                .set(&DataKey::Payment(id_bytes.clone()), &record);

            payment_ids.push_back(id_bytes.clone());

            // Emit PaymentCreated event — one per batch entry.
            env.events().publish(
                (
                    soroban_sdk::Symbol::new(&env, "BATCH"),
                    soroban_sdk::Symbol::new(&env, "payment_created"),
                ),
                (id_bytes, merchant.clone(), item.amount),
            );
        }

        counter += count as u64;
        env.storage().instance().set(&DataKey::Counter, &counter);

        let mut batch_seed = Bytes::new(&env);
        batch_seed.extend_from_array(&(env.ledger().sequence() as u64).to_be_bytes());
        batch_seed.append(&merchant.clone().to_xdr(&env));
        batch_seed.extend_from_array(&counter.to_be_bytes());
        batch_seed.extend_from_array(&(count as u64).to_be_bytes());
        let batch_id: BytesN<32> = env.crypto().sha256(&batch_seed).into();
        env.events().publish(
            (
                soroban_sdk::Symbol::new(&env, "BATCH"),
                soroban_sdk::Symbol::new(&env, "batch_created"),
            ),
            BatchCreatedEvent {
                batch_id,
                merchant,
                count,
                payment_ids: payment_ids.clone(),
            },
        );

        payment_ids
    }

    /// Admin: set or clear the optional MerchantRegistry contract address.
    pub fn set_registry(env: Env, registry: Option<Address>) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .unwrap_or_else(|| panic!("contract not initialized"));
        admin.require_auth();

        match &registry {
            Some(addr) => env
                .storage()
                .instance()
                .set(&DataKey::RegistryContract, addr),
            None => env.storage().instance().remove(&DataKey::RegistryContract),
        }

        env.events().publish(
            (
                soroban_sdk::Symbol::new(&env, "BATCH"),
                soroban_sdk::Symbol::new(&env, "registry_updated"),
            ),
            (registry,),
        );
    }

    /// Return the configured MerchantRegistry address, if any.
    pub fn get_registry(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::RegistryContract)
    }

    /// Return the configured minimum payment amount.
    pub fn get_min_amount(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::MinAmount)
            .unwrap_or_else(|| panic!("contract not initialized"))
    }

    /// Return the configured maximum payment amount.
    pub fn get_max_amount(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::MaxAmount)
            .unwrap_or_else(|| panic!("contract not initialized"))
    }

    /// Return the configured maximum batch size.
    pub fn get_max_batch_size(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::MaxBatchSize)
            .unwrap_or(DEFAULT_MAX_BATCH_SIZE)
    }

    pub fn max_batch_size(env: Env) -> u32 {
        Self::get_max_batch_size(env)
    }

    /// Return the total number of payments created so far.
    pub fn get_payment_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::Counter)
            .unwrap_or(0u64)
    }

    /// Look up a single payment record by its ID.
    pub fn get_payment(env: Env, id: BytesN<32>) -> Option<PaymentRecord> {
        env.storage().persistent().get(&DataKey::Payment(id))
    }
}
