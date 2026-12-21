#![no_std]

mod test;

use soroban_sdk::{contract, contractimpl, contracttype, vec, Address, Bytes, Env, String, Vec};

/// Minimum number of approvals required before a proposal auto-executes.
///
/// SECURITY INVARIANT: `THRESHOLD` must NEVER be less than 2. Both `propose`
/// and `approve` call `maybe_execute`, which auto-executes as soon as
/// `proposal.approvals.len() >= THRESHOLD`. A fresh proposal already carries a
/// single approval (the proposer), so a threshold of 1 would let a lone proposer
/// immediately self-execute every proposal, silently defeating the entire
/// multisig premise. If this constant is ever made configurable, the setter
/// MUST enforce `assert!(new_threshold >= 2)`.
const MAX_ADMINS: u32 = 10;
const THRESHOLD: u32 = 2;
const EXPIRY_SECONDS: u64 = 24 * 60 * 60; // 24 hours

/// Maximum allowed length of a proposal's `operation` string.
const MAX_OPERATION_LEN: u32 = 64;
/// Maximum allowed length of a proposal's `args` payload, in bytes.
const MAX_ARGS_LEN: u32 = 1024;

/// TTL extension parameters for persistent `DataKey::Proposal` entries.
///
/// Persistent entries are archived once their TTL lapses. Active governance
/// proposals awaiting threshold signatures must survive well beyond the
/// default ledger retention window, so we extend their TTL on creation and on
/// every approval/signature. `PROPOSAL_TTL_THRESHOLD` is the remaining-TTL
/// watermark below which an extension is triggered; `PROPOSAL_TTL_EXTEND_TO`
/// is the target TTL (in ledgers) applied when extending.
const PROPOSAL_TTL_THRESHOLD: u32 = 100_000;
const PROPOSAL_TTL_EXTEND_TO: u32 = 500_000;

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub id: u64,
    pub proposer: Address,
    pub operation: String,
    pub args: Bytes,
    pub approvals: Vec<Address>,
    pub created_at: u64,
    pub expires_at: u64,
    pub executed: bool,
    pub rejected: bool,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admins,
    Threshold,
    NextProposalId,
    Proposal(u64),
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ProposalCreatedEvent {
    pub proposal_id: u64,
    pub proposer: Address,
    pub operation: String,
    pub expires_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ProposalApprovedEvent {
    pub proposal_id: u64,
    pub approver: Address,
    pub approvals: u32,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ProposalRejectedEvent {
    pub proposal_id: u64,
    pub rejecter: Address,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ProposalExecutedEvent {
    pub proposal_id: u64,
    pub operation: String,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ProposalPrunedEvent {
    pub proposal_id: u64,
}

/// Multisig admin **attestation / signaling** contract.
///
/// IMPORTANT: This contract does NOT execute proposals against any real
/// contract state. The `operation` and `args` fields carried by a [`Proposal`]
/// are opaque, caller-supplied metadata: they are stored and echoed back in
/// events, but they are NEVER interpreted, decoded, or dispatched as a
/// cross-contract call anywhere in this contract. Marking a proposal as
/// `executed` (see [`MultisigAdminContract::maybe_execute`]) only flips a
/// signaling flag and emits a `proposal_executed` event.
///
/// Applying the real effect described by `operation`/`args` is the
/// responsibility of an external, off-chain relayer that watches for the
/// `proposal_executed` event and performs the corresponding action itself.
/// Integrators MUST NOT assume that an `executed` proposal has already changed
/// any on-chain state.
#[contract]
pub struct MultisigAdminContract;

#[contractimpl]
impl MultisigAdminContract {
    pub fn __constructor(env: Env, admin1: Address, admin2: Address, admin3: Address) {
        if admin1 == admin2 || admin1 == admin3 || admin2 == admin3 {
            panic!("admins must be unique");
        }

        let admins = vec![&env, admin1, admin2, admin3];
        env.storage().instance().set(&DataKey::Admins, &admins);
        env.storage().instance().set(&DataKey::Threshold, &THRESHOLD);
        env.storage().instance().set(&DataKey::NextProposalId, &0u64);
    }

    pub fn propose(env: Env, caller: Address, operation: String, args: Bytes) -> u64 {
        caller.require_auth();
        Self::require_admin(&env, &caller);
        if operation.len() == 0 {
            panic!("operation must not be empty");
        }
        if operation.len() > MAX_OPERATION_LEN {
            panic!("operation exceeds maximum length of 64");
        }
        if args.len() > MAX_ARGS_LEN {
            panic!("args exceeds maximum length of 1024 bytes");
        }

        let mut next_id: u64 = env.storage().instance().get(&DataKey::NextProposalId).unwrap_or(0);
        let proposal_id = next_id;
        // Use checked arithmetic so that exhausting the u64 id space fails
        // loudly instead of silently reusing an id (which would overwrite an
        // existing stored Proposal at the same key).
        next_id = next_id.checked_add(1).expect("proposal id overflow");
        env.storage().instance().set(&DataKey::NextProposalId, &next_id);

        let now = env.ledger().timestamp();
        let mut approvals = vec![&env];
        approvals.push_back(caller.clone());

        let mut proposal = Proposal {
            id: proposal_id,
            proposer: caller.clone(),
            operation: operation.clone(),
            args,
            approvals,
            created_at: now,
            expires_at: now.saturating_add(EXPIRY_SECONDS),
            executed: false,
            rejected: false,
        };

        env.events().publish(
            ("MULTISIG", "proposal_created"),
            ProposalCreatedEvent {
                proposal_id,
                proposer: caller,
                operation: operation.clone(),
                expires_at: proposal.expires_at,
            },
        );

        // A fresh proposal holds only the proposer's approval, so with the
        // required THRESHOLD >= 2 it cannot auto-execute here. See the
        // THRESHOLD invariant above.
        Self::maybe_execute(&env, &mut proposal);
        let key = DataKey::Proposal(proposal_id);
        env.storage().persistent().set(&key, &proposal);
        // Extend the persistent TTL so the freshly created proposal survives
        // beyond the default ledger retention window while awaiting signatures.
        env.storage().persistent().extend_ttl(
            &key,
            PROPOSAL_TTL_THRESHOLD,
            PROPOSAL_TTL_EXTEND_TO,
        );
        proposal_id
    }

    pub fn approve(env: Env, caller: Address, proposal_id: u64) {
        caller.require_auth();
        Self::require_admin(&env, &caller);

        let key = DataKey::Proposal(proposal_id);
        let mut proposal: Proposal = env
            .storage()
            .persistent()
            .get(&key)
            .expect("proposal not found");

        if env.ledger().timestamp() > proposal.expires_at {
            panic!("proposal expired");
        }
        if proposal.executed {
            panic!("proposal already executed");
        }
        if proposal.rejected {
            panic!("proposal already rejected");
        }
        if caller == proposal.proposer {
            panic!("proposer cannot approve twice");
        }
        if Self::has_approved(&proposal.approvals, &caller) {
            panic!("already approved");
        }

        proposal.approvals.push_back(caller.clone());
        env.events().publish(
            ("MULTISIG", "proposal_approved"),
            ProposalApprovedEvent {
                proposal_id,
                approver: caller,
                approvals: proposal.approvals.len(),
            },
        );

        // Auto-executes only once approvals reach THRESHOLD (>= 2), which
        // requires at least one distinct approve
        Self::maybe_execute(&env, &mut proposal);
        env.storage().persistent().set(&key, &proposal);
        env.storage().persistent().extend_ttl(
            &key,
            PROPOSAL_TTL_THRESHOLD,
            PROPOSAL_TTL_EXTEND_TO,
        );
    }

    pub fn reject_proposal(env: Env, caller: Address, proposal_id: u64) {
        caller.require_auth();
        Self::require_admin(&env, &caller);

        let key = DataKey::Proposal(proposal_id);
        let mut proposal: Proposal = env
            .storage()
            .persistent()
            .get(&key)
            .expect("proposal not found");

        if proposal.executed {
            panic!("proposal already executed");
        }
        if proposal.rejected {
            panic!("proposal already rejected");
        }

        proposal.rejected = true;
        env.storage().persistent().set(&key, &proposal);
        env.storage().persistent().extend_ttl(
            &key,
            PROPOSAL_TTL_THRESHOLD,
            PROPOSAL_TTL_EXTEND_TO,
        );

        env.events().publish(
            ("MULTISIG", "proposal_rejected"),
            ProposalRejectedEvent {
                proposal_id,
                rejecter: caller,
            },
        );
    }

    pub fn execute_proposal(env: Env, caller: Address, proposal_id: u64) {
        caller.require_auth();
        Self::require_admin(&env, &caller);

        let key = DataKey::Proposal(proposal_id);
        let mut proposal: Proposal = env
            .storage()
            .persistent()
            .get(&key)
            .expect("proposal not found");

        if env.ledger().timestamp() > proposal.expires_at {
            panic!("proposal expired");
        }
        if proposal.executed {
            panic!("proposal already executed");
        }
        if proposal.rejected {
            panic!("proposal already rejected");
        }
        if proposal.approvals.len() < Self::threshold(&env) {
            panic!("insufficient approvals");
        }

        Self::maybe_execute(&env, &mut proposal);
        env.storage().persistent().set(&key, &proposal);
        env.storage().persistent().extend_ttl(
            &key,
            PROPOSAL_TTL_THRESHOLD,
            PROPOSAL_TTL_EXTEND_TO,
        );
    }

    pub fn get_proposal(env: Env, proposal_id: u64) -> Proposal {
        env.storage()
            .persistent()
            .get(&DataKey::Proposal(proposal_id))
            .expect("proposal not found")
    }

    pub fn get_admins(env: Env) -> Vec<Address> {
        env.storage()
            .instance()
            .get(&DataKey::Admins)
            .expect("admins not set")
    }

    pub fn get_threshold(env: Env) -> u32 {
        Self::threshold(&env)
    }

    pub fn prune_proposal(env: Env, caller: Address, proposal_id: u64) {
        caller.require_auth();
        Self::require_admin(&env, &caller);

        let key = DataKey::Proposal(proposal_id);
        let proposal: Proposal = env
            .storage()
            .persistent()
            .get(&key)
            .expect("proposal not found");

        if !proposal.executed && !proposal.rejected {
            panic!("proposal still active");
        }

        env.storage().persistent().remove(&key);
        env.events().publish(
            ("MULTISIG", "proposal_pruned"),
            ProposalPrunedEvent { proposal_id },
        );
    }

    fn require_admin(env: &Env, caller: &Address) {
        let admins: Vec<Address> = env
            .storage()
            .instance()
            .get(&DataKey::Admins)
            .expect("admins not set");
        if !admins.iter().any(|a| a == *caller) {
            panic!("caller is not an admin");
        }
    }

    fn threshold(env: &Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::Threshold)
            .unwrap_or(THRESHOLD)
    }

    fn has_approved(approvals: &Vec<Address>, caller: &Address) -> bool {
        approvals.iter().any(|a| a == *caller)
    }

    fn maybe_execute(env: &Env, proposal: &mut Proposal) {
        if proposal.executed || proposal.rejected {
            return;
        }
        if proposal.approvals.len() < Self::threshold(env) {
            return;
        }
        proposal.executed = true;
        env.events().publish(
            ("MULTISIG", "proposal_executed"),
            ProposalExecutedEvent {
                proposal_id: proposal.id,
                operation: proposal.operation.clone(),
            },
        );
    }
}
