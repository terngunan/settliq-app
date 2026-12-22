//! # admin_timelock
//!
//! A delay-gated change-scheduling contract. A single `Admin` address may
//! schedule, apply, and cancel parameter changes, subject to a minimum
//! timelock delay.
//!
//! ## Composing with multisig_admin
//!
//! Deploying this contract with its `admin` set to an EOA (externally-owned
//! account / single key) rather than to a `multisig_admin` contract address
//! means that one compromised private key is sufficient to schedule **and**
//! subsequently apply any change once the delay elapses — defeating the
//! purpose of multi-party review.
//!
//! **Recommended deployment**: set the `admin` constructor argument to the
//! deployed address of a `multisig_admin` instance (2-of-3). Every call to
//! `schedule_change`, `apply_change`, and `cancel_change` then requires a
//! `multisig_admin` proposal to reach the 2-of-3 approval threshold before
//! `admin_timelock` will accept it, providing the independent second check
//! the timelock is designed to enforce.
//!
//! See `test.rs` for an integration test that demonstrates this composition.

#![no_std]

mod test;

use soroban_sdk::{
    contract, contractimpl, contracttype, xdr::ToXdr, Address, Bytes, BytesN, Env, String, Vec,
};

const MIN_DELAY_LEDGERS: u32 = 17_280;
const MAX_DELAY_LEDGERS: u32 = 52_560_000; // ~10 years at 5 s/ledger
                                           // ~14 days at 5 s/ledger (14 * 24 * 60 * 60 / 5 = 241_920).
                                           // A pending change that is not applied within this window after its
                                           // execute_after ledger is considered stale and must be re-scheduled.
const GRACE_PERIOD_LEDGERS: u32 = 241_920;
const MAX_PARAM_LEN: u32 = 256;
const MAX_VALUE_LEN: u32 = 4096;
// Upper bound on the instance-stored pending index. schedule_change panics once
// this many changes are pending; apply_change / cancel_change free a slot.
// Existing pending IDs are never evicted.
const MAX_PENDING_CHANGES: u32 = 128;

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub enum ChangeStatus {
    Pending,
    Applied,
    Cancelled,
}

/// A queued admin parameter change.
#[contracttype]
#[derive(Clone, Debug)]
pub struct ScheduledChange {
    pub change_id: BytesN<32>,
    pub param: String,
    pub value: String,
    pub scheduled_at: u32,
    pub execute_after: u32,
    pub status: ChangeStatus,
}

/// Active pending admin rotation proposal with its monotonic proposal identity.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct PendingAdminRotation {
    pub proposal_id: u64,
    pub pending_admin: Address,
    pub execute_after: u32,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    Counter,
    RotationCounter,
    Change(BytesN<32>),
    PendingList,
    /// Pending admin address proposed via `propose_rotate_admin`, together with
    /// the ledger sequence number after which `accept_rotate_admin` may be
    /// called.  Cleared once the rotation is accepted (#9).
    PendingAdmin,
    /// The earliest ledger at which the pending admin rotation may be accepted.
    PendingAdminExecuteAfter,
    /// Monotonic proposal identifier for the active pending admin rotation.
    PendingAdminProposalId,
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

#[contracttype]
struct ChangeScheduledEvent {
    change_id: BytesN<32>,
    param: String,
    value: String,
    execute_after: u32,
}

#[contracttype]
struct ChangeAppliedEvent {
    change_id: BytesN<32>,
    param: String,
    value: String,
}

#[contracttype]
struct ChangeCancelledEvent {
    change_id: BytesN<32>,
    param: String,
}

#[contracttype]
struct ChangePrunedEvent {
    change_id: BytesN<32>,
}

#[contracttype]
struct AdminRotatedEvent {
    old_admin: Address,
    new_admin: Address,
}

#[contracttype]
struct AdminRotationProposedEvent {
    proposal_id: u64,
    current_admin: Address,
    pending_admin: Address,
    execute_after: u32,
}

#[contracttype]
struct AdminRotationSupersededEvent {
    superseded_proposal_id: u64,
    superseded_admin: Address,
    superseded_execute_after: u32,
    new_proposal_id: u64,
    new_pending_admin: Address,
    new_execute_after: u32,
}

#[contracttype]
struct AdminRotationCancelledEvent {
    proposal_id: u64,
    pending_admin: Address,
}

// ---------------------------------------------------------------------------
// Contract
// ---------------------------------------------------------------------------

#[contract]
pub struct AdminTimelockContract;

#[contractimpl]
impl AdminTimelockContract {
    pub fn __constructor(env: Env, admin: Address) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Counter, &0u64);
        env.storage()
            .instance()
            .set(&DataKey::PendingList, &Vec::<BytesN<32>>::new(&env));
    }

    /// Propose a two-step, timelocked admin rotation.
    ///
    /// The current admin authorizes the proposal. The pending admin, its
    /// earliest acceptance ledger, and a monotonic proposal ID are stored; the
    /// new admin must then call `accept_rotate_admin` after the delay elapses.
    /// If a prior proposal is still pending, it is superseded, an explicit
    /// `admin_rotation_superseded` event is emitted, and only the latest
    /// proposal remains acceptable.
    pub fn propose_rotate_admin(env: Env, caller: Address, new_admin: Address, delay_ledgers: u32) {
        caller.require_auth();
        Self::require_admin(&env, &caller);
        Self::validate_delay(delay_ledgers);

        let now = env.ledger().sequence();
        let execute_after = now.saturating_add(delay_ledgers);

        let rotation_counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RotationCounter)
            .unwrap_or(0);
        let new_proposal_id = rotation_counter + 1;
        env.storage()
            .instance()
            .set(&DataKey::RotationCounter, &new_proposal_id);

        if let Some(superseded_admin) = env
            .storage()
            .instance()
            .get::<DataKey, Address>(&DataKey::PendingAdmin)
        {
            let superseded_execute_after: u32 = env
                .storage()
                .instance()
                .get(&DataKey::PendingAdminExecuteAfter)
                .unwrap_or(0);
            let superseded_proposal_id: u64 = env
                .storage()
                .instance()
                .get(&DataKey::PendingAdminProposalId)
                .unwrap_or(0);
            env.events().publish(
                ("TIMELOCK", "admin_rotation_superseded"),
                AdminRotationSupersededEvent {
                    superseded_proposal_id,
                    superseded_admin,
                    superseded_execute_after,
                    new_proposal_id,
                    new_pending_admin: new_admin.clone(),
                    new_execute_after: execute_after,
                },
            );
        }

        env.storage()
            .instance()
            .set(&DataKey::PendingAdmin, &new_admin);
        env.storage()
            .instance()
            .set(&DataKey::PendingAdminExecuteAfter, &execute_after);
        env.storage()
            .instance()
            .set(&DataKey::PendingAdminProposalId, &new_proposal_id);

        env.events().publish(
            ("TIMELOCK", "admin_rotation_proposed"),
            AdminRotationProposedEvent {
                proposal_id: new_proposal_id,
                current_admin: caller,
                pending_admin: new_admin,
                execute_after,
            },
        );
    }

    /// Accept a previously proposed admin rotation once the timelock delay has
    /// elapsed. The pending admin must authorize the acceptance.
    pub fn accept_rotate_admin(env: Env, new_admin: Address) {
        new_admin.require_auth();

        let pending: Address = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdmin)
            .expect("No pending admin rotation");
        if pending != new_admin {
            panic!("Caller is not the pending admin");
        }

        let execute_after: u32 = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdminExecuteAfter)
            .expect("No pending admin rotation");
        if env.ledger().sequence() < execute_after {
            panic!("Admin rotation delay has not elapsed");
        }

        let old_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        env.storage().instance().remove(&DataKey::PendingAdmin);
        env.storage()
            .instance()
            .remove(&DataKey::PendingAdminExecuteAfter);
        env.storage()
            .instance()
            .remove(&DataKey::PendingAdminProposalId);

        env.events().publish(
            ("TIMELOCK", "admin_rotated"),
            AdminRotatedEvent {
                old_admin,
                new_admin,
            },
        );
    }

    /// Queue a parameter change. Returns the change_id.
    /// delay_ledgers must be at least MIN_DELAY_LEDGERS (~24 hours at 5 s/ledger)
    /// and at most MAX_DELAY_LEDGERS (~10 years at 5 s/ledger).
    pub fn schedule_change(
        env: Env,
        caller: Address,
        param: String,
        value: String,
        delay_ledgers: u32,
    ) -> BytesN<32> {
        caller.require_auth();
        Self::require_admin(&env, &caller);

        // Validate param string (issue #86: prevent empty or unbounded strings)
        if param.len() == 0 {
            panic!("param must not be empty");
        }
        if param.len() > MAX_PARAM_LEN {
            panic!("param exceeds maximum length");
        }

        // Validate value string (issue #86: prevent unbounded strings)
        if value.len() > MAX_VALUE_LEN {
            panic!("value exceeds maximum length");
        }

        Self::validate_delay(delay_ledgers);

        let counter: u64 = env.storage().instance().get(&DataKey::Counter).unwrap();
        let new_counter = counter + 1;
        env.storage()
            .instance()
            .set(&DataKey::Counter, &new_counter);

        let mut seed = Bytes::new(&env);
        seed.append(&env.current_contract_address().to_xdr(&env));
        seed.extend_from_array(&new_counter.to_be_bytes());
        let change_id: BytesN<32> = env.crypto().sha256(&seed).into();

        let now = env.ledger().sequence();
        let execute_after = now.saturating_add(delay_ledgers);

        let change = ScheduledChange {
            change_id: change_id.clone(),
            param: param.clone(),
            value: value.clone(),
            scheduled_at: now,
            execute_after,
            status: ChangeStatus::Pending,
        };

        env.storage()
            .persistent()
            .set(&DataKey::Change(change_id.clone()), &change);

        let mut pending: Vec<BytesN<32>> = env
            .storage()
            .instance()
            .get(&DataKey::PendingList)
            .unwrap_or_else(|| Vec::new(&env));
        if pending.len() >= MAX_PENDING_CHANGES {
            panic!("pending change index is full");
        }
        pending.push_back(change_id.clone());
        env.storage()
            .instance()
            .set(&DataKey::PendingList, &pending);

        env.events().publish(
            ("TIMELOCK", "change_scheduled"),
            ChangeScheduledEvent {
                change_id: change_id.clone(),
                param,
                value,
                execute_after,
            },
        );

        change_id
    }

    /// Execute a queued change after the delay has elapsed.
    ///
    /// # Important — attestation only
    ///
    /// This contract is a **pure attestation / signaling contract**. Calling
    /// `apply_change` does **not** make any on-chain state change to another
    /// contract. It flips the change status to `Applied` and emits a
    /// `change_applied` event. Applying the actual change to a target contract
    /// (e.g. updating `fee_calculator`'s fee tiers) is the sole responsibility
    /// of an **external relayer** that listens for `change_applied` events and
    /// then invokes the target contract directly.
    pub fn apply_change(env: Env, caller: Address, change_id: BytesN<32>) {
        caller.require_auth();
        Self::require_admin(&env, &caller);

        let mut change = Self::get_change(env.clone(), change_id.clone());

        if change.status != ChangeStatus::Pending {
            panic!("Change is not pending");
        }
        if env.ledger().sequence() < change.execute_after {
            panic!("Delay period has not elapsed");
        }
        if env.ledger().sequence() > change.execute_after.saturating_add(GRACE_PERIOD_LEDGERS) {
            panic!("Change execution window has expired");
        }

        change.status = ChangeStatus::Applied;
        env.storage()
            .persistent()
            .set(&DataKey::Change(change_id.clone()), &change);
        Self::remove_from_pending(&env, &change_id);

        env.events().publish(
            ("TIMELOCK", "change_applied"),
            ChangeAppliedEvent {
                change_id,
                param: change.param,
                value: change.value,
            },
        );
    }

    /// Cancel a pending change before it is applied.
    pub fn cancel_change(env: Env, caller: Address, change_id: BytesN<32>) {
        caller.require_auth();
        Self::require_admin(&env, &caller);

        let mut change = Self::get_change(env.clone(), change_id.clone());

        if change.status != ChangeStatus::Pending {
            panic!("Change is not pending");
        }

        change.status = ChangeStatus::Cancelled;
        env.storage()
            .persistent()
            .set(&DataKey::Change(change_id.clone()), &change);
        Self::remove_from_pending(&env, &change_id);

        env.events().publish(
            ("TIMELOCK", "change_cancelled"),
            ChangeCancelledEvent {
                change_id,
                param: change.param,
            },
        );
    }

    /// Cancel a pending admin rotation proposed via `propose_rotate_admin`.
    pub fn cancel_rotate_admin(env: Env, caller: Address) {
        caller.require_auth();
        Self::require_admin(&env, &caller);

        let pending_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdmin)
            .expect("No pending admin rotation");
        let proposal_id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdminProposalId)
            .unwrap_or(0);

        env.storage().instance().remove(&DataKey::PendingAdmin);
        env.storage()
            .instance()
            .remove(&DataKey::PendingAdminExecuteAfter);
        env.storage()
            .instance()
            .remove(&DataKey::PendingAdminProposalId);

        env.events().publish(
            ("TIMELOCK", "admin_rotation_cancelled"),
            AdminRotationCancelledEvent {
                proposal_id,
                pending_admin,
            },
        );
    }

    /// Remove a change that has been applied or cancelled from persistent storage.
    pub fn prune_change(env: Env, caller: Address, change_id: BytesN<32>) {
        caller.require_auth();
        Self::require_admin(&env, &caller);

        let change = Self::get_change(env.clone(), change_id.clone());
        if change.status == ChangeStatus::Pending {
            panic!("Cannot prune a pending change");
        }

        env.storage()
            .persistent()
            .remove(&DataKey::Change(change_id.clone()));

        env.events().publish(
            ("TIMELOCK", "change_pruned"),
            ChangePrunedEvent { change_id },
        );
    }

    /// Fetch a scheduled change by id. Panics if it does not exist (including
    /// after it has been pruned).
    pub fn get_change(env: Env, change_id: BytesN<32>) -> ScheduledChange {
        env.storage()
            .persistent()
            .get(&DataKey::Change(change_id))
            .expect("Change not found")
    }

    /// Ids of all changes that are still pending.
    pub fn list_pending(env: Env) -> Vec<BytesN<32>> {
        env.storage()
            .instance()
            .get(&DataKey::PendingList)
            .unwrap_or_else(|| Vec::new(&env))
    }

    pub fn get_admin(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Admin).unwrap()
    }

    pub fn get_pending_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::PendingAdmin)
    }

    /// Return the active pending admin rotation proposal (ID, pending address,
    /// and earliest acceptance ledger), or `None` if no rotation is pending.
    pub fn get_pending_admin_rotation(env: Env) -> Option<PendingAdminRotation> {
        let pending_admin: Address = env.storage().instance().get(&DataKey::PendingAdmin)?;
        let execute_after: u32 = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdminExecuteAfter)?;
        let proposal_id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdminProposalId)
            .unwrap_or(0);
        Some(PendingAdminRotation {
            proposal_id,
            pending_admin,
            execute_after,
        })
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

impl AdminTimelockContract {
    fn require_admin(env: &Env, caller: &Address) {
        let admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if &admin != caller {
            panic!("Not admin");
        }
    }

    fn validate_delay(delay_ledgers: u32) {
        // Validate delay range (issue #85: prevent astronomical timelock lockouts)
        if delay_ledgers < MIN_DELAY_LEDGERS {
            panic!("delay_ledgers must be >= 17280 (24 h)");
        }
        if delay_ledgers > MAX_DELAY_LEDGERS {
            panic!("delay_ledgers must be <= 52560000 (~10 years)");
        }
    }

    /// Rebuilds the pending index without `change_id`.
    fn remove_from_pending(env: &Env, change_id: &BytesN<32>) {
        let pending: Vec<BytesN<32>> = env
            .storage()
            .instance()
            .get(&DataKey::PendingList)
            .unwrap_or_else(|| Vec::new(env));

        let mut remaining = Vec::new(env);
        for id in pending.iter() {
            if &id != change_id {
                remaining.push_back(id);
            }
        }

        env.storage()
            .instance()
            .set(&DataKey::PendingList, &remaining);
    }
}
