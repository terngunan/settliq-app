#![no_std]

mod test;

use soroban_sdk::{
    contract, contractimpl, contracttype, Address, Env,
};

// ── TTL management (Issue #245) ─────────────────────────────────────────────
//
// Persistent storage entries expire and are archived if their TTL is not
// extended. Role assignments and the SuperAdminCount counter must be kept
// alive, otherwise administrator access controls would silently expire.
//
// `PERSISTENT_TTL_THRESHOLD`: if the remaining TTL is below this value, the
// entry is extended. `PERSISTENT_TTL_EXTEND_TO`: the TTL the entry is bumped
// to when extended.
const PERSISTENT_TTL_THRESHOLD: u32 = 100_000;
const PERSISTENT_TTL_EXTEND_TO: u32 = 500_000;

// ── Role ────────────────────────────────────────────────────────────────────

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub enum Role {
    ReadOnly,
    ComplianceAdmin,
    OperationsAdmin,
    SuperAdmin,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Role(Address),
    SuperAdminCount,
}

// ── Role change events (Issue #406) ─────────────────────────────────────────
//
// Event compatibility contract:
//
// All role mutations publish a single, stable event shape so an off-chain
// consumer can reconstruct the full grant / reassignment / revoke sequence
// for an account. The event data is `RoleChangedEvent`:
//
//   - `account`:      the account whose role changed
//   - `previous_role`: the role held before the change (`None` if unassigned)
//   - `current_role`:  the role held after the change (`None` if revoked)
//   - `changed_by`:    the caller that performed the change
//
// The topic tuple is `("RBAC", "role_changed")` for every mutation. The
// transition kind is derived from the data, not from the topic:
//
//   - grant:        previous_role == None, current_role == Some(role)
//   - reassignment: previous_role == Some(old), current_role == Some(new)
//                   with old != new
//   - repeated:     previous_role == Some(role), current_role == Some(role)
//                   (a same-role grant is distinguishable from a reassignment)
//   - revoke:       previous_role == Some(old), current_role == None
//
// Compatibility guarantees: the topic tuple and the field names/types of
// `RoleChangedEvent` are stable. New fields may only be appended in a
// backwards-compatible manner; existing fields will not be renamed, removed,
// or have their types changed.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct RoleChangedEvent {
    pub account: Address,
    pub previous_role: Option<Role>,
    pub current_role: Option<Role>,
    pub changed_by: Address,
}

#[contract]
pub struct RbacAccessContract;

#[contractimpl]
impl RbacAccessContract {
    pub fn __constructor(env: Env, super_admin: Address) {
        // Issue #1026: Store roles in persistent() instead of instance()
        env.storage()
            .persistent()
            .set(&DataKey::Role(super_admin), &Role::SuperAdmin);
        env.storage()
            .persistent()
            .set(&DataKey::SuperAdminCount, &1u32);

        // Issue #245: extend TTL for the entries created during init.
        Self::extend_role_ttl(&env, &super_admin);
        Self::extend_super_admin_count_ttl(&env);
    }

    pub fn grant_role(env: Env, caller: Address, account: Address, role: Role) {
        caller.require_auth();
        Self::require_role(&env, &caller, Role::SuperAdmin);

        // Read the account's existing role (if any) before overwriting it.
        // This is required to correctly maintain SuperAdminCount for both:
        //   - Issue #13: upgrading an existing non-SuperAdmin to SuperAdmin
        //     (has() was true so the old code never incremented the count)
        //   - Issue #14: demoting an existing SuperAdmin to a lower role
        //     (the old code never decremented the count on demotion via grant_role)
        let existing_role: Option<Role> = env
            .storage()
            .persistent()
            .get(&DataKey::Role(account.clone()));

        let is_becoming_super_admin =
            role == Role::SuperAdmin && existing_role != Some(Role::SuperAdmin);

        let is_demoting_super_admin =
            existing_role == Some(Role::SuperAdmin) && role != Role::SuperAdmin;

        // Issue #14: block demoting the last SuperAdmin or self-demotion via grant_role.
        if is_demoting_super_admin {
            if caller == account {
                panic!("cannot demote own super admin role");
            }
            let count: u32 = env
                .storage()
                .persistent()
                .get(&DataKey::SuperAdminCount)
                .unwrap_or(0);
            if count <= 1 {
                panic!("cannot demote last super admin");
            }
        }

        env.storage()
            .persistent()
            .set(&DataKey::Role(account.clone()), &role);

        // Issue #245: extend TTL for the role entry we just wrote.
        Self::extend_role_ttl(&env, &account);

        // Issue #13: increment count when any account (new or pre-existing) becomes SuperAdmin.
        if is_becoming_super_admin {
            let count: u32 = env
                .storage()
                .persistent()
                .get(&DataKey::SuperAdminCount)
                .unwrap_or(0);
            env.storage()
                .persistent()
                .set(&DataKey::SuperAdminCount, &(count + 1));
            // Issue #245: extend TTL for the updated counter.
            Self::extend_super_admin_count_ttl(&env);
        }

        // Issue #14: decrement count when an existing SuperAdmin is demoted.
        if is_demoting_super_admin {
            let count: u32 = env
                .storage()
                .persistent()
                .get(&DataKey::SuperAdminCount)
                .unwrap_or(0);
            env.storage()
                .persistent()
                .set(
                    &DataKey::SuperAdminCount,
                    &count.checked_sub(1).expect("SuperAdminCount underflow"),
                );
            // Issue #245: extend TTL for the updated counter.
            Self::extend_super_admin_count_ttl(&env);
        }

        // Issue #406: report the transition with previous and current roles.
        // A repeated same-role grant yields previous_role == current_role,
        // which distinguishes it from a reassignment.
        env.events().publish(
            ("RBAC", "role_changed"),
            RoleChangedEvent {
                account,
                previous_role: existing_role,
                current_role: Some(role),
                changed_by: caller,
            },
        );
    }

    pub fn revoke_role(env: Env, caller: Address, account: Address) {
        caller.require_auth();
        Self::require_role(&env, &caller, Role::SuperAdmin);

        if caller == account {
            panic!("cannot revoke own role");
        }

        let key = DataKey::Role(account.clone());
        if !env.storage().persistent().has(&key) {
            panic!("role not assigned");
        }

        let role: Role = env
            .storage()
            .persistent()
            .get(&key)
            .expect("role not assigned");

        if role == Role::SuperAdmin {
            let count: u32 = env
                .storage()
                .persistent()
                .get(&DataKey::SuperAdminCount)
                .unwrap_or(0);
            if count <= 1 {
                panic!("cannot revoke last super admin");
            }
            env.storage()
                .persistent()
                .set(
                    &DataKey::SuperAdminCount,
                    &count.checked_sub(1).expect("SuperAdminCount underflow"),
                );
            // Issue #245: extend TTL for the updated counter.
            Self::extend_super_admin_count_ttl(&env);
        }

        env.storage().persistent().remove(&key);
        // Issue #406: report the revocation with the previous role and no
        // current role, using the same stable event shape as grant_role.
        env.events().publish(
            ("RBAC", "role_changed"),
            RoleChangedEvent {
                account,
                previous_role: Some(role),
                current_role: None,
                changed_by: caller,
            },
        );
    }

    pub fn get_role(env: Env, account: Address) -> Option<Role> {
        let key = DataKey::Role(account.clone());
        let role: Option<Role> = env.storage().persistent().get(&key);
        // Issue #245: extend TTL when the role entry is accessed.
        if role.is_some() {
            Self::extend_role_ttl(&env, &account);
        }
        role
    }

    /// Issue #246: expose the current number of super administrators.
    ///
    /// Returns the value stored under `DataKey::SuperAdminCount`, or `0` when
    /// the key is unset (e.g. before any super admin has been granted).
    pub fn get_super_admin_count(env: Env) -> u32 {
        let count: u32 = env
            .storage()
            .persistent()
            .get(&DataKey::SuperAdminCount)
            .unwrap_or(0);
        // Issue #245: extend TTL when the counter is accessed.
        if count > 0 {
            Self::extend_super_admin_count_ttl(&env);
        }
        count
    }

    /// Sensitive operation requiring `OperationsAdmin` (or `SuperAdmin`).
    ///
    /// Reference implementation of the role-gating pattern: it enforces
    /// `require_auth()` plus the required role and performs no business logic.
    /// There is intentionally no state mutation or event emission -- integrators
    /// should model real sensitive operations on this pattern and add their own
    /// logic after the gate.
    pub fn execute_operations_task(env: Env, caller: Address) {
        caller.require_auth();
        Self::require_role(&env, &caller, Role::OperationsAdmin);
    }

    /// Sensitive operation requiring `ComplianceAdmin` (or `SuperAdmin`).
    ///
    /// Reference implementation of the role-gating pattern for compliance
    /// workflows: enforces `require_auth()` plus the required role and
    /// performs no business logic.
    pub fn execute_compliance_task(env: Env, caller: Address) {
        caller.require_auth();
        Self::require_role(&env, &caller, Role::ComplianceAdmin);
    }

    // ── Internal helpers ────────────────────────────────────────────────────

    fn require_role(env: &Env, account: &Address, required: Role) {
        let role: Option<Role> = env
            .storage()
            .persistent()
            .get(&DataKey::Role(account.clone()));
        match role {
            Some(Role::SuperAdmin) => {}
            Some(r) if r == required => {}
            _ => panic!("unauthorized"),
        }
    }

    fn extend_role_ttl(env: &Env, account: &Address) {
        let key = DataKey::Role(account.clone());
        env.storage()
            .persistent()
            .extend_ttl(&key, PERSISTENT_TTL_THRESHOLD, PERSISTENT_TTL_EXTEND_TO);
    }

    fn extend_super_admin_count_ttl(env: &Env) {
        env.storage().persistent().extend_ttl(
            &DataKey::SuperAdminCount,
            PERSISTENT_TTL_THRESHOLD,
            PERSISTENT_TTL_EXTEND_TO,
        );
    }
}
