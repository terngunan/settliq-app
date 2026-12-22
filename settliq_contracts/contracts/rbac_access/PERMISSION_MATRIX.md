# `rbac_access` Role Policy & Permission Matrix

This document is the canonical reference for role-based access control in [`rbac_access`](src/lib.rs). Every entry point enforces Soroban authentication (`caller.require_auth()`) for state-mutating or privileged calls, followed by the role check below.

## Roles

| Role | Description |
| :--- | :--- |
| `None` (unassigned) | Account with no entry in `DataKey::Role(account)` |
| `ReadOnly` | Observer role with no privileged task or role-admin permissions |
| `ComplianceAdmin` | Authorized for compliance-gated operations |
| `OperationsAdmin` | Authorized for operations-gated operations |
| `SuperAdmin` | Full administrative authority; satisfies all role checks and manages role assignments |

## Permission Matrix

| Caller Role | Operations (`execute_operations_task`) | Compliance (`execute_compliance_task`) | Role Administration (`grant_role`, `revoke_role`) | Public Queries (`get_role`, `get_super_admin_count`) |
| :--- | :---: | :---: | :---: | :---: |
| `None` (unassigned) | Deny (`unauthorized`) | Deny (`unauthorized`) | Deny (`unauthorized`) | Allow |
| `ReadOnly` | Deny (`unauthorized`) | Deny (`unauthorized`) | Deny (`unauthorized`) | Allow |
| `ComplianceAdmin` | Deny (`unauthorized`) | Allow | Deny (`unauthorized`) | Allow |
| `OperationsAdmin` | Allow | Deny (`unauthorized`) | Deny (`unauthorized`) | Allow |
| `SuperAdmin` | Allow | Allow | Allow* | Allow |

\* **Role Administration Invariants for `SuperAdmin`:**
- A `SuperAdmin` cannot demote themselves via `grant_role` (`cannot demote own super admin role`).
- The last remaining `SuperAdmin` cannot be demoted via `grant_role` (`cannot demote last super admin`).
- A `SuperAdmin` cannot revoke their own role via `revoke_role` (`cannot revoke own role`).
- The last remaining `SuperAdmin` cannot be revoked via `revoke_role` (`cannot revoke last super admin`).
- `revoke_role` requires the target account to currently hold a role (`role not assigned`).

## Policy Rules

1. **No implicit hierarchy between sibling roles:** `OperationsAdmin` and `ComplianceAdmin` are independent. Holding one does not grant access to the other's tasks.
2. **`SuperAdmin` override:** `require_role` grants access whenever the caller holds `Role::SuperAdmin` or the exact `required` role.
3. **Authentication first:** Every privileged entry point calls `caller.require_auth()` before checking `require_role`.
4. **Verification:** The table-driven authorization tests in [`src/test.rs`](src/test.rs) cross-check every role against operations, compliance, and role administration.
