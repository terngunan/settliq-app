# Fee Distributor

## Decommissioning tokens with fee balances

A token cannot be removed from the distributor while it still holds an accrued
fee balance. `remove_allowed_token` rejects removal when the token's fee
balance is nonzero, because the distribution path would otherwise reject the
token and the accrued fees would become unreachable.

### Required workflow before removal

1. **Distribute or withdraw all accrued fees** for the token using the
   distributor's distribution/withdrawal path until the token's fee balance is
   zero.
2. **Remove the token** by calling `remove_allowed_token`. Once the fee balance
   is zero, removal succeeds.

In short: a token must be fully distributed (zero fee balance) before it can be
decommissioned. Attempting to remove a token with a remaining balance fails
with an error directing callers to complete the withdrawal/distribution
workflow first.
