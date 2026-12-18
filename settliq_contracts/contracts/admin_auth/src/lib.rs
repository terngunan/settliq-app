#![no_std]

mod test;

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env, Vec};

/// Number of ledgers below which a persistent admin entry is considered
/// close to expiry and should be bumped. ~30 days at 5s/ledger.
pub const TTL_THRESHOLD_LEDGERS: u32 = 518_400;
/// Number of ledgers to extend a persistent admin entry to when bumped.
/// ~60 days at 5s/ledger.
pub const TTL_BUMP_LEDGERS: u32 = 1_036_800;

/// Maximum number of admin entries `list_admins` will return in a single
/// call. Caps ledger iteration so a caller cannot request an unbounded page
/// and exhaust Soroban CPU/memory limits.
pub const MAX_PAGE_SIZE: u32 = 50;

/// Admin roles. Admin accounts are stored separately from merchant accounts
/// as a deployment convention — the contract itself does not cross-check
/// against a merchant registry, so the separation is upheld by the caller
/// (e.g. the off-chain deployment script) rather than enforced on-chain.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub enum AdminRole {
    Admin,
    SuperAdmin,
}

/// Separately-credentialed admin account, distinct from the merchant entity.
#[contracttype]
#[derive(Clone, Debug)]
pub struct AdminUser {
    pub admin: Address,
    pub role: AdminRole,
    pub active: bool,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    SuperAdmin,
    Admin(Address),
    /// Slot-based index entry: maps a sequential position to an admin address.
    /// Each admin gets its own persistent key so the index never grows in a
    /// single storage entry — no single value inflates with the roster size.
    AdminAt(u32),
    /// Scalar count of how many admin slots have been allocated.
    /// Stored in instance storage as a single small integer.
    AdminCount,
    /// Reverse index: maps an admin address to its slot in `AdminAt`, so
    /// revocation can locate the slot without scanning the roster. Rosters
    /// created before this index existed have no entry; `revoke_admin` backfills
    /// them on the first revocation that misses.
    AdminSlot(Address),
}

/// Writes the reverse slot index entry for `admin` and bumps its TTL.
fn set_admin_slot(env: &Env, admin: &Address, slot: u32) {
    let key = DataKey::AdminSlot(admin.clone());
    env.storage().persistent().set(&key, &slot);
    env.storage()
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD_LEDGERS, TTL_BUMP_LEDGERS);
}

#[contracttype]
struct AdminAddedEvent {
    admin: Address,
    role: AdminRole,
}

#[contracttype]
struct AdminRevokedEvent {
    admin: Address,
}

#[contracttype]
struct AdminRoleChangedEvent {
    admin: Address,
    old_role: AdminRole,
    new_role: AdminRole,
}

#[contracttype]
struct SuperAdminTransferredEvent {
    previous: Address,
    new: Address,
}

#[contracttype]
struct AdminDeactivatedEvent {
    admin: Address,
}

#[contracttype]
struct AdminReactivatedEvent {
    admin: Address,
}

#[contract]
pub struct AdminAuthContract;

#[contractimpl]
impl AdminAuthContract {
    /// Bootstrap the store with a single SuperAdmin. All other admin accounts
    /// are created exclusively through `add_admin` (the CLI seed/script path).
    pub fn __constructor(env: Env, super_admin: Address) {
        env.storage().instance().set(&DataKey::SuperAdmin, &super_admin);
        Self::save(
            &env,
            AdminUser {
                admin: super_admin.clone(),
                role: AdminRole::SuperAdmin,
                active: true,
            },
        );
        // Slot 0 holds the super_admin address; count starts at 1.
        env.storage()
            .persistent()
            .set(&DataKey::AdminAt(0), &super_admin);
        Self::extend_admin_at_ttl(&env, 0);
        set_admin_slot(&env, &super_admin, 0);
        env.storage().instance().set(&DataKey::AdminCount, &1u32);
    }

    /// Add an admin to the separate credential store. SuperAdmin only.
    /// If the address is already an admin with the same role, this is a no-op
    /// (no write, no event) so repeated assignments are idempotent. If the role
    /// differs, it is updated and a distinct `AdminRoleChangedEvent` is emitted
    /// instead of `AdminAddedEvent`, so off-chain consumers can distinguish new
    /// grants from privilege changes.
    pub fn add_admin(env: Env, caller: Address, admin: Address, role: AdminRole) {
        caller.require_auth();
        Self::require_super_admin(&env, &caller);
        let existing: Option<AdminUser> = env.storage().persistent().get(&DataKey::Admin(admin.clone()));
        if let Some(old_user) = existing {
            // Same role repeated: nothing changed, so emit nothing.
            if old_user.role == role {
                return;
            }
            // Genuine role change on an existing admin — emit a distinct event.
            Self::save(
                &env,
                AdminUser {
                    admin: admin.clone(),
                    role: role.clone(),
                    active: old_user.active,
                },
            );
            env.events().publish(
                ("ADMIN_AUTH", "admin_role_changed"),
                AdminRoleChangedEvent {
                    admin,
                    old_role: old_user.role,
                    new_role: role,
                },
            );
        } else {
            // New admin — write a fresh slot and bump the count.
            Self::save(
                &env,
                AdminUser {
                    admin: admin.clone(),
                    role: role.clone(),
                    active: true,
                },
            );
            let count: u32 = env
                .storage()
                .instance()
                .get(&DataKey::AdminCount)
                .unwrap_or(0);
            env.storage()
                .persistent()
                .set(&DataKey::AdminAt(count), &admin.clone());
            Self::extend_admin_at_ttl(&env, count);
            set_admin_slot(&env, &admin, count);
            env.storage()
                .instance()
                .set(&DataKey::AdminCount, &(count + 1));
            env.events().publish(
                ("ADMIN_AUTH", "admin_added"),
                AdminAddedEvent {
                    admin,
                    role,
                },
            );
        }
    }

    /// Remove an admin from the credential store. SuperAdmin only.
    /// The SuperAdmin cannot revoke their own admin record (fix for #1041).
    pub fn revoke_admin(env: Env, caller: Address, admin: Address) {
        caller.require_auth();
        Self::require_super_admin(&env, &caller);

        // Prevent the SuperAdmin from revoking themselves (#1041)
        let super_admin: Address = env.storage().instance().get(&DataKey::SuperAdmin).unwrap();
        if admin == super_admin {
            panic!("cannot revoke super admin");
        }

        let key = DataKey::Admin(admin.clone());
        if !env.storage().persistent().has(&key) {
            panic!("admin not found");
        }
        env.storage().persistent().remove(&key);

        // Swap-and-shrink: find the slot holding `admin` via the reverse index,
        // replace it with the last slot's address, then remove the last slot and
        // decrement the count. This keeps all slots contiguous without touching
        // unrelated entries.
        let count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::AdminCount)
            .unwrap_or(0);
        let slot_key = DataKey::AdminSlot(admin.clone());
        let indexed_slot: Option<u32> = env.storage().persistent().get(&slot_key);
        let found_slot: Option<u32> = match indexed_slot {
            Some(slot) => Some(slot),
            None => {
                // Legacy roster (no reverse index yet): one-time full scan that
                // backfills the index for every slot so later revocations are O(1).
                let mut found: Option<u32> = None;
                for i in 0..count {
                    let slot_addr: Address = env
                        .storage()
                        .persistent()
                        .get(&DataKey::AdminAt(i))
                        .unwrap();
                    set_admin_slot(&env, &slot_addr, i);
                    if slot_addr == admin {
                        found = Some(i);
                    }
                }
                found
            }
        };
        if let Some(slot) = found_slot {
            let last = count - 1;
            if slot != last {
                // Move the last entry into the vacated slot and update its index.
                let last_addr: Address = env
                    .storage()
                    .persistent()
                    .get(&DataKey::AdminAt(last))
                    .unwrap();
                env.storage()
                    .persistent()
                    .set(&DataKey::AdminAt(slot), &last_addr);
                Self::extend_admin_at_ttl(&env, slot);
                set_admin_slot(&env, &last_addr, slot);
            }
            env.storage().persistent().remove(&DataKey::AdminAt(last));
            env.storage()
                .instance()
                .set(&DataKey::AdminCount, &last);
        }
        env.storage().persistent().remove(&slot_key);

        env.events().publish(
            ("ADMIN_AUTH", "admin_revoked"),
            AdminRevokedEvent { admin },
        );
    }

    /// Transfer SuperAdmin rights to a new address. SuperAdmin only (#1042).
    ///
    /// After transfer the previous super admin's record is demoted to
    /// `AdminRole::Admin` so that only the new holder retains SuperAdmin
    /// credentials (#11).
    pub fn transfer_super_admin(env: Env, caller: Address, new_super_admin: Address) {
        caller.require_auth();
        Self::require_super_admin(&env, &caller);

        if caller == new_super_admin {
            panic!("cannot transfer to self");
        }

        // Demote the outgoing super admin. Its roster slot is left untouched.
        let mut previous = Self::read_admin(&env, &caller).unwrap();
        previous.role = AdminRole::Admin;
        Self::save(&env, previous);

        // Grant SuperAdmin to the incoming address, creating a roster slot if needed.
        match Self::read_admin(&env, &new_super_admin) {
            Some(mut existing) => {
                if !existing.active {
                    panic!("admin inactive");
                }
                existing.role = AdminRole::SuperAdmin;
                Self::save(&env, existing);
            }
            None => {
                Self::save(
                    &env,
                    AdminUser {
                        admin: new_super_admin.clone(),
                        role: AdminRole::SuperAdmin,
                        active: true,
                    },
                );
                Self::append_slot(&env, &new_super_admin);
            }
        }

        env.storage()
            .instance()
            .set(&DataKey::SuperAdmin, &new_super_admin);

        env.events().publish(
            ("ADMIN_AUTH", "super_admin_transferred"),
            SuperAdminTransferredEvent {
                previous: caller,
                new: new_super_admin,
            },
        );
    }

    /// Look up an admin record. Returns `None` for addresses that were never
    /// added or have been revoked.
    pub fn get_admin(env: Env, admin: Address) -> Option<AdminUser> {
        Self::read_admin(&env, &admin)
    }

    /// True when the address holds an active admin record (any role).
    pub fn is_admin(env: Env, admin: Address) -> bool {
        Self::is_active(&env, &admin)
    }

    /// Require the caller to authenticate and hold an active admin record.
    /// Panics with "unauthorized admin" otherwise.
    pub fn authorize(env: Env, admin: Address) {
        admin.require_auth();
        if !Self::is_active(&env, &admin) {
            panic!("unauthorized admin");
        }
    }

    /// Deactivate an admin without removing it from the roster. SuperAdmin only.
    /// The SuperAdmin cannot deactivate their own record.
    pub fn deactivate_admin(env: Env, caller: Address, admin: Address) {
        caller.require_auth();
        Self::require_super_admin(&env, &caller);
        if admin == Self::super_admin(&env) {
            panic!("cannot deactivate super admin");
        }
        let mut user = Self::read_admin(&env, &admin).unwrap_or_else(|| panic!("admin not found"));
        user.active = false;
        Self::save(&env, user);

        env.events().publish(
            ("ADMIN_AUTH", "admin_deactivated"),
            AdminDeactivatedEvent { admin },
        );
    }

    /// Re-enable a previously deactivated admin. SuperAdmin only.
    pub fn reactivate_admin(env: Env, caller: Address, admin: Address) {
        caller.require_auth();
        Self::require_super_admin(&env, &caller);
        let mut user = Self::read_admin(&env, &admin).unwrap_or_else(|| panic!("admin not found"));
        user.active = true;
        Self::save(&env, user);

        env.events().publish(
            ("ADMIN_AUTH", "admin_reactivated"),
            AdminReactivatedEvent { admin },
        );
    }

    /// Number of live roster slots (including the SuperAdmin at slot 0).
    pub fn admin_count(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::AdminCount)
            .unwrap_or(0)
    }

    /// Return up to `limit` roster addresses starting at slot `offset`.
    /// `limit` is capped at `MAX_PAGE_SIZE`; out-of-range offsets return an
    /// empty page.
    pub fn list_admins(env: Env, offset: u32, limit: u32) -> Vec<Address> {
        let count = Self::admin_count(env.clone());
        let end = offset
            .saturating_add(limit.min(MAX_PAGE_SIZE))
            .min(count);
        let mut page = Vec::new(&env);
        for slot in offset..end {
            let addr: Address = env
                .storage()
                .persistent()
                .get(&DataKey::AdminAt(slot))
                .unwrap();
            page.push_back(addr);
        }
        page
    }
}

// ── Internal helpers ─────────────────────────────────────────────────────────

impl AdminAuthContract {
    fn read_admin(env: &Env, admin: &Address) -> Option<AdminUser> {
        env.storage()
            .persistent()
            .get(&DataKey::Admin(admin.clone()))
    }

    fn is_active(env: &Env, admin: &Address) -> bool {
        match Self::read_admin(env, admin) {
            Some(user) => user.active,
            None => false,
        }
    }

    fn super_admin(env: &Env) -> Address {
        env.storage().instance().get(&DataKey::SuperAdmin).unwrap()
    }

    /// Panics with "not super admin" unless `caller` is the stored SuperAdmin
    /// and holds an active SuperAdmin record.
    fn require_super_admin(env: &Env, caller: &Address) {
        let is_stored = *caller == Self::super_admin(env);
        let has_role = match Self::read_admin(env, caller) {
            Some(user) => user.active && user.role == AdminRole::SuperAdmin,
            None => false,
        };
        if !(is_stored && has_role) {
            panic!("not super admin");
        }
    }

    fn save(env: &Env, user: AdminUser) {
        let key = DataKey::Admin(user.admin.clone());
        env.storage().persistent().set(&key, &user);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD_LEDGERS, TTL_BUMP_LEDGERS);
    }

    /// Write `admin` into the next free roster slot and bump the count.
    fn append_slot(env: &Env, admin: &Address) {
        let count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::AdminCount)
            .unwrap_or(0);
        env.storage()
            .persistent()
            .set(&DataKey::AdminAt(count), admin);
        Self::extend_admin_at_ttl(env, count);
        env.storage()
            .instance()
            .set(&DataKey::AdminCount, &(count + 1));
    }

    fn extend_admin_at_ttl(env: &Env, slot: u32) {
        env.storage().persistent().extend_ttl(
            &DataKey::AdminAt(slot),
            TTL_THRESHOLD_LEDGERS,
            TTL_BUMP_LEDGERS,
        );
    }
}
