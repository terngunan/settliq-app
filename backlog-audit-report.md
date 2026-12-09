# Settliq backlog audit

The checked-out revision matched GitHub main at the start of the audit. The initial inventory contained 350 issues. The final inventory contained 382 issues (132 open and 250 closed).

| Outcome | Drafts |
| --- | ---: |
| Original backlog | 152 |
| Previously published and removed | 94 |
| Unpublished drafts audited | 58 |
| PASS | 32 |
| Newly published and removed | 32 |
| DUPLICATE and removed | 12 |
| INVALID and removed | 2 |
| NEEDS REVIEW | 12 |
| Publication unconfirmed | 0 |
| NEEDS REVIEW drafts removed at the maintainer’s request | 12 |
| Final backlog | 0 |

## Previous publications

All 94 issues exist (94 open and 0 closed). Their titles and draft sections match. ISSUE-221 / #390 changes one phrase from “ends in” to “ends after” while preserving the same problem, evidence, and criteria.

| Draft | GitHub issue | Published title |
| --- | --- | --- |
| ISSUE-149 | [#330](https://github.com/terngunan/settliq-app/issues/330) | auth: Invalidate existing sessions on password reset |
| ISSUE-151 | [#331](https://github.com/terngunan/settliq-app/issues/331) | auth: Map concurrent merchant registration conflicts consistently |
| ISSUE-152 | [#332](https://github.com/terngunan/settliq-app/issues/332) | auth: Keep merchant creation consistent with initial session issuance |
| ISSUE-154 | [#333](https://github.com/terngunan/settliq-app/issues/333) | auth: Use the reset DTO password field in the controller |
| ISSUE-155 | [#334](https://github.com/terngunan/settliq-app/issues/334) | auth: Describe the actual access and refresh token response in OpenAPI |
| ISSUE-156 | [#335](https://github.com/terngunan/settliq-app/issues/335) | auth: Validate malformed email types before normalization |
| ISSUE-157 | [#336](https://github.com/terngunan/settliq-app/issues/336) | auth: Enforce bcrypt's password limit in bytes |
| ISSUE-158 | [#337](https://github.com/terngunan/settliq-app/issues/337) | merchants: Correct the API-key rotation grace-period claim |
| ISSUE-159 | [#338](https://github.com/terngunan/settliq-app/issues/338) | merchants: Mark credential issuance responses as non-cacheable |
| ISSUE-161 | [#339](https://github.com/terngunan/settliq-app/issues/339) | backend: Restore composition of the backend root module |
| ISSUE-162 | [#340](https://github.com/terngunan/settliq-app/issues/340) | database: Supply the DataSource required by migration commands |
| ISSUE-163 | [#341](https://github.com/terngunan/settliq-app/issues/341) | backend: Make dependency installation reproducible |
| ISSUE-164 | [#342](https://github.com/terngunan/settliq-app/issues/342) | database: Provide a baseline schema for empty PostgreSQL databases |
| ISSUE-165 | [#343](https://github.com/terngunan/settliq-app/issues/343) | health: Bound the database probe's wait time |
| ISSUE-166 | [#344](https://github.com/terngunan/settliq-app/issues/344) | health: Parse the Horizon timeout environment value |
| ISSUE-167 | [#345](https://github.com/terngunan/settliq-app/issues/345) | health: Validate the Horizon probe response shape |
| ISSUE-168 | [#346](https://github.com/terngunan/settliq-app/issues/346) | health: Provide an explicit readiness probe contract |
| ISSUE-169 | [#347](https://github.com/terngunan/settliq-app/issues/347) | health: Publish safe component messages through detailed health |
| ISSUE-170 | [#348](https://github.com/terngunan/settliq-app/issues/348) | waitlist export: Validate filter types and date windows |
| ISSUE-171 | [#349](https://github.com/terngunan/settliq-app/issues/349) | waitlist export: Quote structural characters in CSV fields |
| ISSUE-172 | [#350](https://github.com/terngunan/settliq-app/issues/350) | waitlist export: Record who requested a data export |
| ISSUE-173 | [#351](https://github.com/terngunan/settliq-app/issues/351) | waitlist: Validate country codes consistently with export filters |
| ISSUE-174 | [#352](https://github.com/terngunan/settliq-app/issues/352) | waitlist: Stabilize queue ordering when timestamps tie |
| ISSUE-176 | [#353](https://github.com/terngunan/settliq-app/issues/353) | backend: Correlate sanitized HTTP errors with server logs |
| ISSUE-177 | [#354](https://github.com/terngunan/settliq-app/issues/354) | backend: Close application resources on termination |
| ISSUE-178 | [#355](https://github.com/terngunan/settliq-app/issues/355) | backend: Provide a configurable Swagger exposure policy |
| ISSUE-180 | [#356](https://github.com/terngunan/settliq-app/issues/356) | compose: Keep developer database exposure local |
| ISSUE-181 | [#357](https://github.com/terngunan/settliq-app/issues/357) | compose: Isolate container names per Compose project |
| ISSUE-182 | [#358](https://github.com/terngunan/settliq-app/issues/358) | compose: Provision Grafana from the tracked configuration |
| ISSUE-183 | [#359](https://github.com/terngunan/settliq-app/issues/359) | compose: Add a backend healthcheck to the local stack |
| ISSUE-184 | [#360](https://github.com/terngunan/settliq-app/issues/360) | CI: Cancel superseded runs for the same pull request |
| ISSUE-185 | [#361](https://github.com/terngunan/settliq-app/issues/361) | CI: Fail when the promised WASM artifact is missing |
| ISSUE-186 | [#362](https://github.com/terngunan/settliq-app/issues/362) | CI: Add a formatting gate for Rust sources |
| ISSUE-188 | [#363](https://github.com/terngunan/settliq-app/issues/363) | deploy: Prevent concurrent contract rollout to one network |
| ISSUE-189 | [#364](https://github.com/terngunan/settliq-app/issues/364) | deploy: Publish a machine-readable deployment manifest |
| ISSUE-190 | [#365](https://github.com/terngunan/settliq-app/issues/365) | deploy: Preserve Stellar CLI failure diagnostics |
| ISSUE-191 | [#366](https://github.com/terngunan/settliq-app/issues/366) | deploy: Check out-of-band contract wiring before rollout |
| ISSUE-192 | [#367](https://github.com/terngunan/settliq-app/issues/367) | deploy: Pin Stellar CLI used for contract deployment |
| ISSUE-193 | [#368](https://github.com/terngunan/settliq-app/issues/368) | deploy: Retain previous release WASM for the rollback window |
| ISSUE-194 | [#369](https://github.com/terngunan/settliq-app/issues/369) | audit report: Distinguish scanner errors from findings |
| ISSUE-195 | [#370](https://github.com/terngunan/settliq-app/issues/370) | audit report: Retain a copy for repository maintainers |
| ISSUE-196 | [#371](https://github.com/terngunan/settliq-app/issues/371) | admin_auth: Restore the complete administrative authorization contract |
| ISSUE-197 | [#372](https://github.com/terngunan/settliq-app/issues/372) | admin_auth: Make roster removal independent of roster length |
| ISSUE-198 | [#373](https://github.com/terngunan/settliq-app/issues/373) | admin_auth: Avoid reporting unchanged assignments as role changes |
| ISSUE-199 | [#374](https://github.com/terngunan/settliq-app/issues/374) | admin_timelock: Restore the full scheduled-change implementation |
| ISSUE-200 | [#375](https://github.com/terngunan/settliq-app/issues/375) | admin_timelock: Bound the pending change index |
| ISSUE-203 | [#376](https://github.com/terngunan/settliq-app/issues/376) | batch_payments: Make retried batch creation idempotent |
| ISSUE-204 | [#377](https://github.com/terngunan/settliq-app/issues/377) | batch_payments: Cap aggregate batch value separately from item limits |
| ISSUE-206 | [#378](https://github.com/terngunan/settliq-app/issues/378) | batch_payments: Include item order in batch observability |
| ISSUE-207 | [#379](https://github.com/terngunan/settliq-app/issues/379) | fee_calculator: Define idempotency for settled-volume updates |
| ISSUE-208 | [#380](https://github.com/terngunan/settliq-app/issues/380) | fee_calculator: Bound and measure fee schedule lookup cost |
| ISSUE-209 | [#381](https://github.com/terngunan/settliq-app/issues/381) | fee_distributor: Avoid overflow when calculating a representable split |
| ISSUE-210 | [#382](https://github.com/terngunan/settliq-app/issues/382) | fee_distributor: Bound allowed-token roster cost |
| ISSUE-211 | [#383](https://github.com/terngunan/settliq-app/issues/383) | fee_distributor: Emit token allowlist change events |
| ISSUE-212 | [#384](https://github.com/terngunan/settliq-app/issues/384) | fee_distributor: Define decommissioning for tokens with fee balances |
| ISSUE-213 | [#385](https://github.com/terngunan/settliq-app/issues/385) | fee_distributor: Register the existing fee-split tests with Cargo |
| ISSUE-215 | [#386](https://github.com/terngunan/settliq-app/issues/386) | liquidity_router: Compare depth thresholds without truncating across the boundary |
| ISSUE-217 | [#387](https://github.com/terngunan/settliq-app/issues/387) | liquidity_router: Make pool integration failure explicit |
| ISSUE-218 | [#388](https://github.com/terngunan/settliq-app/issues/388) | merchant_registry: Define a maximum merchant display-name size |
| ISSUE-219 | [#389](https://github.com/terngunan/settliq-app/issues/389) | merchant_registry: Make governance handover proposals expire |
| ISSUE-221 | [#390](https://github.com/terngunan/settliq-app/issues/390) | multisig_admin: Recover complete proposal execution source |
| ISSUE-223 | [#391](https://github.com/terngunan/settliq-app/issues/391) | escrow: Make the configured default TTL usable by deposit callers |
| ISSUE-224 | [#392](https://github.com/terngunan/settliq-app/issues/392) | escrow: Include asset identity in deposit events |
| ISSUE-226 | [#393](https://github.com/terngunan/settliq-app/issues/393) | escrow: Distinguish partial release from final release in event consumers |
| ISSUE-228 | [#394](https://github.com/terngunan/settliq-app/issues/394) | escrow: Separate two-asset emergency drain cooldown accounting |
| ISSUE-229 | [#395](https://github.com/terngunan/settliq-app/issues/395) | escrow: Provide emergency signer lifecycle management |
| ISSUE-230 | [#396](https://github.com/terngunan/settliq-app/issues/396) | escrow: Record successful WASM upgrades in the audit stream |
| ISSUE-232 | [#397](https://github.com/terngunan/settliq-app/issues/397) | payment_request: Keep expiry from ending a confirmed payout workflow |
| ISSUE-233 | [#398](https://github.com/terngunan/settliq-app/issues/398) | payment_request: Scope client-supplied request IDs to merchants |
| ISSUE-234 | [#399](https://github.com/terngunan/settliq-app/issues/399) | payment_request: Align active-record retention with configured expiry |
| ISSUE-235 | [#400](https://github.com/terngunan/settliq-app/issues/400) | payment_request: Document functions and state transitions for settlement clients |
| ISSUE-236 | [#401](https://github.com/terngunan/settliq-app/issues/401) | platform_stats: Make metric ingestion idempotent across retries |
| ISSUE-237 | [#402](https://github.com/terngunan/settliq-app/issues/402) | platform_stats: Align the active-payment window with the reported metric |
| ISSUE-238 | [#403](https://github.com/terngunan/settliq-app/issues/403) | platform_stats: Define units and rounding for recorded USD volume |
| ISSUE-240 | [#404](https://github.com/terngunan/settliq-app/issues/404) | reconciliation: Publish cross-language Merkle proof fixtures |
| ISSUE-241 | [#405](https://github.com/terngunan/settliq-app/issues/405) | reconciliation: Distinguish missing batches from invalid proofs |
| ISSUE-242 | [#406](https://github.com/terngunan/settliq-app/issues/406) | rbac_access: Report role changes with previous and current roles |
| ISSUE-243 | [#407](https://github.com/terngunan/settliq-app/issues/407) | rbac_access: Publish the role policy as a permission matrix |
| ISSUE-244 | [#408](https://github.com/terngunan/settliq-app/issues/408) | settlement_ledger: Handle overflow in settlement amount validation |
| ISSUE-246 | [#409](https://github.com/terngunan/settliq-app/issues/409) | settlement_ledger: Carry business settlement time in the recorded event |
| ISSUE-247 | [#410](https://github.com/terngunan/settliq-app/issues/410) | slippage_protection: Compare exactly at fractional basis-point boundaries |
| ISSUE-248 | [#411](https://github.com/terngunan/settliq-app/issues/411) | slippage_protection: Separate configured overrides from inherited defaults |
| ISSUE-249 | [#412](https://github.com/terngunan/settliq-app/issues/412) | slippage_protection: Bound storage used by pair policies |
| ISSUE-250 | [#413](https://github.com/terngunan/settliq-app/issues/413) | slippage_protection: Provide a durable client-facing failure signal |
| ISSUE-253 | [#414](https://github.com/terngunan/settliq-app/issues/414) | stellar_confirmations: Use one escrow binding per pending confirmation lifecycle |
| ISSUE-254 | [#415](https://github.com/terngunan/settliq-app/issues/415) | status page: Restore and verify the client script |
| ISSUE-255 | [#416](https://github.com/terngunan/settliq-app/issues/416) | status page: Announce changing service status to assistive technology |
| ISSUE-256 | [#417](https://github.com/terngunan/settliq-app/issues/417) | status page: Respect reduced-motion preferences while loading |
| ISSUE-257 | [#418](https://github.com/terngunan/settliq-app/issues/418) | status page: Give the status view a navigable heading structure |
| ISSUE-259 | [#419](https://github.com/terngunan/settliq-app/issues/419) | status worker: Allow the served page to execute under its own CSP |
| ISSUE-260 | [#420](https://github.com/terngunan/settliq-app/issues/420) | status worker: Reject invalid upstream payloads consistently |
| ISSUE-261 | [#421](https://github.com/terngunan/settliq-app/issues/421) | status worker: Enforce read-only HTTP methods |
| ISSUE-263 | [#422](https://github.com/terngunan/settliq-app/issues/422) | Grafana: Evaluate database outages using a database health signal |
| ISSUE-264 | [#423](https://github.com/terngunan/settliq-app/issues/423) | Grafana: Distinguish absent uptime telemetry from observed downtime |

## New publications

GitHub confirms 32 issues (32 open and 0 closed). Priority is in the issue body under the existing P0–P3 convention. ISSUE-220’s title now names roster pagination. Each issue includes expected behavior, and phrasing was clarified where needed to match the source.

| Draft | GitHub issue | Published title | Priority | Labels |
| --- | --- | --- | --- | --- |
| ISSUE-148 | [#424](https://github.com/terngunan/settliq-app/issues/424) | auth: Expire unused refresh-token rows | P2 | enhancement |
| ISSUE-201 | [#425](https://github.com/terngunan/settliq-app/issues/425) | admin_timelock: Define replacement semantics for pending admin rotations | P2 | enhancement |
| ISSUE-202 | [#426](https://github.com/terngunan/settliq-app/issues/426) | admin_timelock: Namespace scheduled-change IDs by contract instance | P2 | enhancement |
| ISSUE-205 | [#427](https://github.com/terngunan/settliq-app/issues/427) | batch_payments: Quantify resource usage at the supported batch boundary | P2 | enhancement |
| ISSUE-220 | [#428](https://github.com/terngunan/settliq-app/issues/428) | merchant_registry: Detect roster changes during pagination | P2 | enhancement |
| ISSUE-225 | [#429](https://github.com/terngunan/settliq-app/issues/429) | escrow: Keep open disputes reviewable throughout resolution | P2 | enhancement |
| ISSUE-231 | [#430](https://github.com/terngunan/settliq-app/issues/430) | escrow: Expose enough liability data for pre-drain reconciliation | P2 | enhancement |
| ISSUE-239 | [#431](https://github.com/terngunan/settliq-app/issues/431) | reconciliation: Bound proof verification work | P2 | enhancement |
| ISSUE-245 | [#432](https://github.com/terngunan/settliq-app/issues/432) | settlement_ledger: Provide an explicit settlement asset convention | P2 | enhancement |
| ISSUE-252 | [#433](https://github.com/terngunan/settliq-app/issues/433) | stellar_confirmations: Extend TTL only for stored confirmation records | P2 | bug |
| ISSUE-258 | [#434](https://github.com/terngunan/settliq-app/issues/434) | status page: Expose upstream freshness explicitly | P2 | enhancement |
| ISSUE-262 | [#435](https://github.com/terngunan/settliq-app/issues/435) | status worker: Verify edge response caching behavior | P2 | enhancement |
| ISSUE-265 | [#436](https://github.com/terngunan/settliq-app/issues/436) | Grafana: Compare idle payment counts during business hours correctly | P2 | bug |
| ISSUE-266 | [#437](https://github.com/terngunan/settliq-app/issues/437) | Grafana: Retain queue depth when one queue state is absent | P2 | enhancement |
| ISSUE-267 | [#438](https://github.com/terngunan/settliq-app/issues/438) | Grafana: Separate settlement failure alerts from low sample noise | P2 | enhancement |
| ISSUE-268 | [#439](https://github.com/terngunan/settliq-app/issues/439) | Grafana: Validate log-alert provisioning against the alert schema | P2 | bug |
| ISSUE-269 | [#440](https://github.com/terngunan/settliq-app/issues/440) | Grafana: Display an explicit cache hit-rate idle state | P2 | enhancement |
| ISSUE-271 | [#441](https://github.com/terngunan/settliq-app/issues/441) | Grafana: Connect the latency dashboard to a defined backend histogram | P2 | enhancement |
| ISSUE-272 | [#442](https://github.com/terngunan/settliq-app/issues/442) | logs: Keep correlation IDs searchable without indexing each request | P2 | enhancement |
| ISSUE-276 | [#443](https://github.com/terngunan/settliq-app/issues/443) | security docs: Reference the actual dependency audit output | P3 | documentation |
| ISSUE-277 | [#444](https://github.com/terngunan/settliq-app/issues/444) | deployment docs: Define post-deploy verification for contract wiring | P2 | documentation |
| ISSUE-279 | [#445](https://github.com/terngunan/settliq-app/issues/445) | coverage: Track backend and contracts patch coverage independently | P3 | enhancement |
| ISSUE-280 | [#446](https://github.com/terngunan/settliq-app/issues/446) | contracts: Pin a shared Rust toolchain for local builds and CI | P2 | enhancement |
| ISSUE-282 | [#447](https://github.com/terngunan/settliq-app/issues/447) | deploy: Verify build outputs before invoking network operations | P2 | enhancement |
| ISSUE-284 | [#448](https://github.com/terngunan/settliq-app/issues/448) | auth: Scope bearer tokens to a deployment issuer and audience | P2 | enhancement |
| ISSUE-285 | [#449](https://github.com/terngunan/settliq-app/issues/449) | backend: Exclude test sources from production compilation | P2 | enhancement |
| ISSUE-286 | [#450](https://github.com/terngunan/settliq-app/issues/450) | auth: Verify route authentication through a real request pipeline | P2 | enhancement |
| ISSUE-290 | [#451](https://github.com/terngunan/settliq-app/issues/451) | escrow: Assert recorded token transfer authorization in integration tests | P2 | enhancement |
| ISSUE-291 | [#452](https://github.com/terngunan/settliq-app/issues/452) | fee_distributor: Expose the configured distribution split | P2 | enhancement |
| ISSUE-292 | [#453](https://github.com/terngunan/settliq-app/issues/453) | waitlist export: Add a private response caching policy | P2 | enhancement |
| ISSUE-294 | [#454](https://github.com/terngunan/settliq-app/issues/454) | auth: Normalize recovery email consistently with registration | P2 | enhancement |
| ISSUE-296 | [#455](https://github.com/terngunan/settliq-app/issues/455) | status worker: Validate the configured upstream origin before fetching | P2 | enhancement |

## Remaining draft audit

| Draft | Classification | Related GitHub issues | Reason |
| --- | --- | --- | --- |
| ISSUE-032 | DUPLICATE | [#77](https://github.com/terngunan/settliq-app/issues/77) | The counter increments already use checked arithmetic. The remaining negative-volume condition is the exact validation tracked in #77. |
| ISSUE-082 | INVALID | — | Node normalizes incoming header names to lowercase, and ApiKeyStrategy already trims the header before lookup. |
| ISSUE-147 | DUPLICATE | [#32](https://github.com/terngunan/settliq-app/issues/32) | Single-use refresh rotation and rejection of reused credentials are part of #32. |
| ISSUE-148 | PASS | — | Refresh deletes expired rows only when presented; the entity has no expiry index and the repository has no scheduled cleanup. |
| ISSUE-150 | DUPLICATE | [#118](https://github.com/terngunan/settliq-app/issues/118), [#209](https://github.com/terngunan/settliq-app/issues/209) | The remaining expiry enforcement is part of #118’s requirement to reject expired reset tokens, alongside #209’s atomic conditional update. |
| ISSUE-153 | NEEDS REVIEW | [#117](https://github.com/terngunan/settliq-app/issues/117) | Generate and revoke save independently loaded rows, but the draft has no ordering contract that distinguishes an erroneous outcome from expected last-write-wins behavior. |
| ISSUE-160 | NEEDS REVIEW | [#342](https://github.com/terngunan/settliq-app/issues/342) | The TypeORM relation uses default naming alongside merchantId. Confirm effective metadata and nullability against the baseline schema before filing an independent migration. |
| ISSUE-175 | NEEDS REVIEW | — | The deletion route documents database deletion. Retained export and backup stores and their lifecycles need operator confirmation. |
| ISSUE-179 | DUPLICATE | [#132](https://github.com/terngunan/settliq-app/issues/132) | The Compose issue explicitly calls for building backend/Dockerfile and accepting a running backend connected to PostgreSQL. |
| ISSUE-187 | DUPLICATE | [#236](https://github.com/terngunan/settliq-app/issues/236) | Deployment scripts supplying payment_request constructor arguments are explicit acceptance criteria in #236. |
| ISSUE-201 | PASS | — | propose_rotate_admin overwrites both pending fields and only emits a normal proposal event; callers have no proposal ID or explicit supersession signal. |
| ISSUE-202 | PASS | — | schedule_change hashes only a per-instance counter; an ID format that incorporates the instance can preserve existing lookups. |
| ISSUE-205 | PASS | — | The contract accepts a ceiling of 100; tests cover the setter boundary, but tracked batch resource fixtures do not measure a 100-item batch with registry integration. |
| ISSUE-214 | DUPLICATE | [#23](https://github.com/terngunan/settliq-app/issues/23), [#223](https://github.com/terngunan/settliq-app/issues/223) | The undeclared event value is in the same entry point and falls under #223’s requirement that the crate compile without unresolved identifiers. #23 covers directional routing. |
| ISSUE-216 | DUPLICATE | [#23](https://github.com/terngunan/settliq-app/issues/23) | Validating both reserves as positive and testing both directions are explicit acceptance criteria in #23. |
| ISSUE-220 | PASS | — | list_merchants exposes offsets into a mutable index without a revision or consistency contract across pages. |
| ISSUE-222 | NEEDS REVIEW | [#390](https://github.com/terngunan/settliq-app/issues/390) | The approval path records individual votes, but truncated proposal execution obscures how signer removal affects previously collected approvals. |
| ISSUE-225 | PASS | [#28](https://github.com/terngunan/settliq-app/issues/28) | dispute performs a one-time finite TTL extension while resolution is unbounded. #28 covered TTL extension on write, including opening a dispute. |
| ISSUE-227 | DUPLICATE | [#52](https://github.com/terngunan/settliq-app/issues/52) | The emergency pause issue explicitly requires resuming operations after balances are restored. |
| ISSUE-231 | PASS | [#52](https://github.com/terngunan/settliq-app/issues/52) | get_balance exposes one payment at a time; there is no asset-scoped liability reconciliation interface or runbook. #52 covers pausing and resumption. |
| ISSUE-239 | PASS | — | verify_settlement iterates over the full proof without documenting or enforcing a supported maximum depth. |
| ISSUE-245 | PASS | [#403](https://github.com/terngunan/settliq-app/issues/403) | SettlementRecord contains amount, fee and net without denomination or asset context. #403 covers a different contract’s statistics. |
| ISSUE-251 | DUPLICATE | [#72](https://github.com/terngunan/settliq-app/issues/72), [#261](https://github.com/terngunan/settliq-app/issues/261) | #72 requires threshold crossing to atomically release real escrow, and #261 covers failure atomicity. The ABI mismatch blocks that acceptance path. |
| ISSUE-252 | PASS | [#260](https://github.com/terngunan/settliq-app/issues/260) | load_payment_state extends TTL after constructing a default for an absent record. This is a first-use regression introduced by the TTL change tracked in #260. |
| ISSUE-258 | PASS | [#415](https://github.com/terngunan/settliq-app/issues/415) | The page lacks an upstream observation timestamp. #415 restores basic fetch and rendering without adding freshness criteria. |
| ISSUE-262 | PASS | — | The worker claims shared edge reuse based on a response header alone, while the tracked Wrangler configuration does not enable Workers Caching or exercise a cache hit. |
| ISSUE-265 | PASS | — | The idle rule compares an idle value of zero with an evaluator that requires a positive value, and the time gate needs explicit vector matching. |
| ISSUE-266 | PASS | — | Direct addition requires both queue-state time series to exist for the same labels, dropping queues with only one state present. |
| ISSUE-267 | PASS | — | The settlement failure rule applies a percentage threshold without a minimum attempted-volume check. |
| ISSUE-268 | PASS | — | The Loki alert file nests a group under rules, while Grafana file provisioning expects a top-level groups collection. |
| ISSUE-269 | PASS | — | The current and trend panels divide by the total request rate with no handling for a zero denominator. |
| ISSUE-270 | NEEDS REVIEW | — | The query includes all statuses, but the tracked code does not define or emit the metric. Confirm whether nonterminal observations are actually emitted and which outcomes are canonical. |
| ISSUE-271 | PASS | — | The latency dashboard names an HTTP histogram and route label that the checked-in Nest backend never emits. |
| ISSUE-272 | PASS | — | The tracked log collector config uses correlationId as a stream label while the Loki dashboard can filter parsed JSON by request ID. |
| ISSUE-273 | NEEDS REVIEW | [#274](https://github.com/terngunan/settliq-app/issues/274) | The tracked positions path is temporary, but current Compose does not run the collector. Confirm the active collector and storage lifecycle before selecting a migration or mount. |
| ISSUE-274 | NEEDS REVIEW | — | No tracked payment metric emitter establishes what the counters count or when the volume metric changes. Confirm the producer and lifecycle contract. |
| ISSUE-275 | INVALID | — | The annual schedule already directs operators to record completed reviews. The draft specifies an internal process template and does not identify a repository implementation defect. |
| ISSUE-276 | PASS | — | The vulnerability-management guide does not link the weekly workflow, explain its current delivery, or provide repository reproduction steps. |
| ISSUE-277 | PASS | [#366](https://github.com/terngunan/settliq-app/issues/366) | The workflow reports IDs and existing docs describe deployment inputs. They lack a post-deploy readback checklist; #366 addresses pre-deploy checks. |
| ISSUE-278 | DUPLICATE | [#283](https://github.com/terngunan/settliq-app/issues/283) | The closing commit for #283 already implemented the CI target, per-contract optimization, and the 64 KB size check. The current Makefile has regressed to the same broken behavior. |
| ISSUE-279 | PASS | — | CI uploads backend and Rust coverage with different flags, but codecov.yml defines only the default patch status. |
| ISSUE-280 | PASS | — | CI and deployment request floating stable, and the checkout has no shared Rust toolchain declaration for those jobs and local builds. |
| ISSUE-281 | NEEDS REVIEW | — | The target-specific linker override is tracked, but no CI job or support statement establishes Windows as a supported host. Confirm prerequisites on a supported Windows build. |
| ISSUE-282 | PASS | [#361](https://github.com/terngunan/settliq-app/issues/361) | Both deployment jobs download a bundle and deploy each WASM in sequence without verifying the complete bundle before the first deployment. #361 is a build/upload check. |
| ISSUE-283 | DUPLICATE | [#23](https://github.com/terngunan/settliq-app/issues/23), [#46](https://github.com/terngunan/settliq-app/issues/46), [#387](https://github.com/terngunan/settliq-app/issues/387) | #387 tracks the failed-pool scenario and its regression test. The old two-argument tests cover behavior already tracked by #46 and #23 and need their fixtures synchronized there. |
| ISSUE-284 | PASS | — | JwtModule and JwtStrategy set the signing key and expiry but define no matching issuer or audience. |
| ISSUE-285 | PASS | — | The compiler config lacks a production spec exclusion, and tests are colocated with source files. |
| ISSUE-286 | PASS | — | The controller tests call methods with mocked dependencies; the protected profile route lacks an HTTP test using the actual JWT strategy. |
| ISSUE-287 | NEEDS REVIEW | [#142](https://github.com/terngunan/settliq-app/issues/142) | The precision and scale are visible, but no tracked authoritative business interval exists. The existing numeric transformer does not define which fee values should be allowed. |
| ISSUE-288 | NEEDS REVIEW | — | The dashboard displays depth and throughput, but the queue emitter and timestamp source are missing from tracked code. |
| ISSUE-289 | NEEDS REVIEW | — | The document names payment providers but the checkout cannot substantiate all claimed integration boundaries or evidence locations. |
| ISSUE-290 | PASS | — | Both escrow fixture builders globally mock authorization; targeted tests could assert the intended authorization and transfer calls using a funded fixture. |
| ISSUE-291 | PASS | — | The fee distributor stores the split and recipients but its read-only queries expose only the admin and permitted tokens. |
| ISSUE-292 | PASS | [#338](https://github.com/terngunan/settliq-app/issues/338) | The protected export sets content type and attachment filename without a private no-store response directive. #338 covers API-key issuance only. |
| ISSUE-293 | DUPLICATE | [#126](https://github.com/terngunan/settliq-app/issues/126), [#335](https://github.com/terngunan/settliq-app/issues/335) | #126 explicitly requires the registration DTO email normalization test. The failing fixture is the acceptance test for that issue, with #335 covering invalid input types. |
| ISSUE-294 | PASS | [#126](https://github.com/terngunan/settliq-app/issues/126) | ForgotPasswordDto validates without normalizing, and AuthService performs an exact lookup. #126’s implementation scope was registration and login. |
| ISSUE-295 | NEEDS REVIEW | [#16](https://github.com/terngunan/settliq-app/issues/16) | The contract enforces ordering and an upper bound. The allowed delay and historical backfill policy are unspecified and need settlement-owner input. |
| ISSUE-296 | PASS | — | The worker interpolates API_ORIGIN directly into the health URL and CSP without shared validation or normalization. |

## Final backlog

The initial audit preserved 12 drafts for further review. The maintainer later requested their removal from the backlog. The backlog now contains zero drafts. The original review reasons are recorded below.

- **ISSUE-153** — Generate and revoke save independently loaded rows, but the draft has no ordering contract that distinguishes an erroneous outcome from expected last-write-wins behavior.
- **ISSUE-160** — The TypeORM relation uses default naming alongside merchantId. Confirm effective metadata and nullability against the baseline schema before filing an independent migration.
- **ISSUE-175** — The deletion route documents database deletion. Retained export and backup stores and their lifecycles need operator confirmation.
- **ISSUE-222** — The approval path records individual votes, but truncated proposal execution obscures how signer removal affects previously collected approvals.
- **ISSUE-270** — The query includes all statuses, but the tracked code does not define or emit the metric. Confirm whether nonterminal observations are actually emitted and which outcomes are canonical.
- **ISSUE-273** — The tracked positions path is temporary, but current Compose does not run the collector. Confirm the active collector and storage lifecycle before selecting a migration or mount.
- **ISSUE-274** — No tracked payment metric emitter establishes what the counters count or when the volume metric changes. Confirm the producer and lifecycle contract.
- **ISSUE-281** — The target-specific linker override is tracked, but no CI job or support statement establishes Windows as a supported host. Confirm prerequisites on a supported Windows build.
- **ISSUE-287** — The precision and scale are visible, but no tracked authoritative business interval exists. The existing numeric transformer does not define which fee values should be allowed.
- **ISSUE-288** — The dashboard displays depth and throughput, but the queue emitter and timestamp source are missing from tracked code.
- **ISSUE-289** — The document names payment providers but the checkout cannot substantiate all claimed integration boundaries or evidence locations.
- **ISSUE-295** — The contract enforces ordering and an upper bound. The allowed delay and historical backfill policy are unspecified and need settlement-owner input.

## Verification

The final GitHub comparison checked the issue number, title, complete body, labels, URL, and title uniqueness for each publication. The semantic review compared the drafts with the open and closed issue inventory, related closure context, and each other. GitHub issue publication and the local Markdown edits were the only changes from this audit. Existing README and waitlist service edits were preserved. No pushes, commits, branches, pull requests, or co-author entries were created. The publication bodies and labels contain no wave, complexity, or story-point metadata. Verification used current source and GitHub records. Repository test suites were outside this audit.

Platform references used in the audit. [Grafana alerting file provisioning](https://grafana.com/docs/grafana/latest/alerting/set-up/provision-alerting-resources/file-provisioning/), [Grafana Promtail lifecycle](https://grafana.com/docs/loki/latest/send-data/promtail/), [Cloudflare Workers cache configuration](https://developers.cloudflare.com/workers/cache/configuration/), [Soroban host 22.1.3 TTL implementation](https://github.com/stellar/rs-soroban-env/blob/v22.1.3/soroban-env-host/src/storage.rs#L435-L455).
