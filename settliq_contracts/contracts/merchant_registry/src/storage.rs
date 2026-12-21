use soroban_sdk::{contracttype, Address, Env};

use crate::types::{DataKey, PendingAdmin};

/// Default window (in ledgers) during which a pending-admin proposal stays
/// actionable. Roughly 7 days at 5s per ledger.
pub const DEFAULT_PENDING_ADMIN_TTL_LEDGERS: u32 = 120_960;

/// Returns the current ledger sequence, used as the proposal timestamp.
pub fn current_ledger(env: &Env) -> u32 {
    env.ledger().sequence()
}

/// Computes the expiration ledger for a new pending-admin proposal.
pub fn pending_admin_expiry(env: &Env) -> u32 {
    current_ledger(env).saturating_add(DEFAULT_PENDING_ADMIN_TTL_LEDGERS)
}

/// Stores a new pending-admin proposal with an explicit expiration ledger.
pub fn set_pending_admin(env: &Env, pending: &PendingAdmin) {
    env.storage().instance().set(&DataKey::PendingAdmin, pending);
}

/// Loads the pending-admin proposal, applying migration semantics for
/// in-flight proposals that were created before expirations existed.
///
/// Legacy proposals (no `expires_at`) are treated as expired so that an
/// unresolved handover cannot remain actionable indefinitely. The stored
/// entry is left untouched; callers must treat `None` as "no actionable
/// proposal" and leave the current administrator unchanged.
pub fn get_pending_admin(env: &Env) -> Option<PendingAdmin> {
    let pending: PendingAdmin = env.storage().instance().get(&DataKey::PendingAdmin)?;
    if pending.expires_at == 0 {
        // Legacy in-flight proposal without an expiration: treat as expired.
        return None;
    }
    if current_ledger(env) > pending.expires_at {
        return None;
    }
    Some(pending)
}

/// Clears the pending-admin proposal (used on acceptance or explicit cancel).
pub fn clear_pending_admin(env: &Env) {
    env.storage().instance().remove(&DataKey::PendingAdmin);
}

/// Returns true when a pending-admin proposal exists and is still within its
/// configured acceptance window.
pub fn has_active_pending_admin(env: &Env) -> bool {
    get_pending_admin(env).is_some()
}
