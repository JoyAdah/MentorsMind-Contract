# Type Documentation

Complete reference for all contract types, enums, and structs used across the
MentorsMind Soroban contracts, including field constraints, usage examples, and
type relationships.

---

## Table of Contents

1. [Core Escrow Types](#core-escrow-types)
   - [EscrowStatus](#escrowstatus)
   - [Escrow](#escrow)
   - [MilestoneStatus](#milestonestatus)
   - [MilestoneSpec](#milestonespec)
   - [MilestoneEscrow](#milestoneescrow)
2. [Event Data Types](#event-data-types)
   - [EscrowCreatedEventData](#escrowcreatedeventdata)
   - [EscrowReleasedEventData](#escrowreleasedeventdata)
   - [EscrowAutoReleasedEventData](#escrowautoreleasdeventdata)
   - [DisputeOpenedEventData](#disputeopenedeventdata)
   - [DisputeResolvedEventData](#disputeresolvedeventdata)
   - [EscrowRefundedEventData](#escrowrefundedeventdata)
   - [ReviewSubmittedEventData](#reviewsubmittedeventdata)
3. [Dispute Evidence Types](#dispute-evidence-types)
   - [EvidenceItem](#evidenceitem)
4. [Signature / Meta-Transaction Types](#signature--meta-transaction-types)
   - [MetaTxAction](#metatxaction)
   - [MetaTxPayload](#metatxpayload)
   - [SigError](#sigerror)
5. [State Machine Types](#state-machine-types)
   - [SubscriptionStatus](#subscriptionstatus)
   - [LoanStatus](#loanstatus)
   - [ISAStatus](#isastatus)
6. [Shared Error Type](#shared-error-type)
   - [SharedError](#sharederror)
7. [Storage Key Enums](#storage-key-enums)
   - [DataKey (Escrow)](#datakey-escrow)
   - [DataKey (DisputeEvidence)](#datakey-disputeevidence)
8. [Type Relationships](#type-relationships)

---

## Core Escrow Types

### EscrowStatus

**File:** `escrow/src/lib.rs`

Represents the lifecycle state of an escrow. State transitions are strictly
enforced — see [State Transition Diagram](#type-relationships).

```rust
pub enum EscrowStatus {
    Active,
    Released,
    Disputed,
    Refunded,
    Resolved,
}
```

| Variant | Description | Allowed Next States |
|---------|-------------|---------------------|
| `Active` | Funds are locked; session is ongoing | `Released`, `Disputed`, `Refunded` |
| `Released` | Funds transferred to mentor (net of fee) | — (terminal) |
| `Disputed` | A party has opened a dispute; evidence can be submitted | `Resolved` |
| `Refunded` | Full amount returned to learner by admin | — (terminal) |
| `Resolved` | Dispute resolved by admin arbitration | — (terminal) |

**Constraints:**
- `Active` is the only state in which `release_funds`, `dispute`, and `try_auto_release` may be called.
- `Disputed` is the only state in which `resolve_dispute` may be called.
- `refund` may be called on both `Active` and `Disputed` escrows.

---

### Escrow

**File:** `escrow/src/lib.rs`

The primary data structure representing a single escrow agreement between a
mentor and a learner.

```rust
pub struct Escrow {
    pub id: u64,
    pub mentor: Address,
    pub learner: Address,
    pub amount: i128,
    pub session_id: Symbol,
    pub status: EscrowStatus,
    pub created_at: u64,
    pub token_address: Address,
    pub platform_fee: i128,
    pub net_amount: i128,
    pub session_end_time: u64,
    pub auto_release_delay: u64,
    pub dispute_reason: Symbol,
    pub resolved_at: u64,
    pub usd_amount: i128,
    pub quoted_token_amount: i128,
    pub send_asset: Address,
    pub dest_asset: Address,
    pub total_sessions: u32,
    pub sessions_completed: u32,
}
```

| Field | Type | Constraint | Description |
|-------|------|-----------|-------------|
| `id` | `u64` | > 0, auto-incremented | Unique escrow identifier assigned at creation |
| `mentor` | `Address` | valid Stellar address | Recipient of released funds |
| `learner` | `Address` | valid Stellar address | Funder of the escrow; can release or dispute |
| `amount` | `i128` | > 0 at creation; ≥ 0 thereafter | Remaining locked amount (decreases on partial release) |
| `session_id` | `Symbol` | ≤ 32 chars | Opaque session identifier, unique per contract |
| `status` | `EscrowStatus` | see above | Current lifecycle state |
| `created_at` | `u64` | unix seconds | Ledger timestamp at escrow creation |
| `token_address` | `Address` | must be on approved list | SEP-41 token contract |
| `platform_fee` | `i128` | ≥ 0; 0 until released or resolved | Fee sent to treasury; repurposed as learner's share in `Resolved` state |
| `net_amount` | `i128` | ≥ 0; 0 until released or resolved | Amount paid to mentor; repurposed as mentor's share in `Resolved` state |
| `session_end_time` | `u64` | unix seconds | When the session ends; gates auto-release window |
| `auto_release_delay` | `u64` | seconds; default 72 h | Delay after `session_end_time` before permissionless auto-release |
| `dispute_reason` | `Symbol` | ≤ 32 chars; empty until disputed | Short reason supplied when dispute was opened |
| `resolved_at` | `u64` | unix seconds; 0 until resolved | Timestamp of `resolve_dispute` call |
| `usd_amount` | `i128` | ≥ 0; 0 for non-USD escrows | USD value at creation (7 decimal precision) |
| `quoted_token_amount` | `i128` | ≥ 0 | Token amount quoted at USD-rate creation |
| `send_asset` | `Address` | | Source asset for path-payment escrows; equals `token_address` for standard escrows |
| `dest_asset` | `Address` | | Destination asset for path-payment escrows |
| `total_sessions` | `u32` | ≥ 1 | Total sessions covered; used for partial releases |
| `sessions_completed` | `u32` | 0 ≤ n ≤ `total_sessions` | Sessions individually released so far |

**Usage Example:**
```rust
// Create a standard single-session escrow
let escrow_id = client.create_escrow(
    &mentor,
    &learner,
    &1_000_000i128,        // amount in token smallest unit
    &Symbol::new(&env, "sess_abc"),
    &usdc_address,
    &session_end_timestamp,
    &1u32,                 // one session
);

let escrow = client.get_escrow(&escrow_id);
assert_eq!(escrow.status, EscrowStatus::Active);
assert_eq!(escrow.total_sessions, 1);
```

---

### MilestoneStatus

**File:** `escrow/src/lib.rs`

Status of an individual milestone within a milestone-based escrow.

```rust
pub enum MilestoneStatus {
    Pending,
    Completed,
    Disputed,
}
```

| Variant | Description |
|---------|-------------|
| `Pending` | Milestone work has not been confirmed yet |
| `Completed` | Learner confirmed milestone completion; funds released |
| `Disputed` | Milestone outcome is under dispute |

---

### MilestoneSpec

**File:** `escrow/src/lib.rs`

Defines a single milestone within a `MilestoneEscrow`.

```rust
pub struct MilestoneSpec {
    pub description_hash: BytesN<32>,
    pub amount: i128,
}
```

| Field | Type | Constraint | Description |
|-------|------|-----------|-------------|
| `description_hash` | `BytesN<32>` | 32-byte hash | SHA-256 or similar commitment to off-chain milestone description |
| `amount` | `i128` | > 0 | Token amount allocated to this milestone |

**Constraint:** The sum of all `MilestoneSpec.amount` values must equal `MilestoneEscrow.total_amount`.

---

### MilestoneEscrow

**File:** `escrow/src/lib.rs`

An escrow with structured milestone-based fund release.

```rust
pub struct MilestoneEscrow {
    pub id: u64,
    pub mentor: Address,
    pub learner: Address,
    pub total_amount: i128,
    pub milestones: Vec<MilestoneSpec>,
    pub milestone_statuses: Vec<MilestoneStatus>,
    pub status: EscrowStatus,
    pub created_at: u64,
    pub token_address: Address,
    pub platform_fee: i128,
    pub net_amount: i128,
}
```

| Field | Type | Constraint | Description |
|-------|------|-----------|-------------|
| `id` | `u64` | auto-incremented | Unique ID within the milestone escrow counter |
| `mentor` | `Address` | | Recipient of milestone payments |
| `learner` | `Address` | | Funder |
| `total_amount` | `i128` | > 0 | Sum of all milestone amounts |
| `milestones` | `Vec<MilestoneSpec>` | len ≥ 1 | Ordered list of milestone definitions |
| `milestone_statuses` | `Vec<MilestoneStatus>` | same length as `milestones` | Status per milestone, parallel to `milestones` |
| `status` | `EscrowStatus` | | Overall escrow lifecycle state |
| `created_at` | `u64` | unix seconds | Creation timestamp |
| `token_address` | `Address` | on approved list | SEP-41 payment token |
| `platform_fee` | `i128` | ≥ 0 | Accumulated fee paid to treasury |
| `net_amount` | `i128` | ≥ 0 | Accumulated net paid to mentor |

---

## Event Data Types

All event data types are `#[contracttype]` and emitted via `env.events().publish()`.

### EscrowCreatedEventData

Emitted when a new escrow is created (`"Escrow"`, `"Created"`, `escrow_id`).

```rust
pub struct EscrowCreatedEventData {
    pub mentor: Address,
    pub learner: Address,
    pub amount: i128,
    pub session_id: Symbol,
    pub token_address: Address,
    pub session_end_time: u64,
}
```

---

### EscrowReleasedEventData

Emitted when funds are released to the mentor (`"Escrow"`, `"Released"`, `escrow_id`).

```rust
pub struct EscrowReleasedEventData {
    pub mentor: Address,
    pub amount: i128,      // gross amount released
    pub net_amount: i128,  // amount after platform fee
    pub platform_fee: i128,
    pub token_address: Address,
}
```

**Note:** `amount` in this event is the gross amount at release time, not the
post-fee amount. Use `net_amount` for the actual mentor payout.

---

### EscrowAutoReleasedEventData

Emitted by `try_auto_release` before the standard `Released` event.

```rust
pub struct EscrowAutoReleasedEventData {
    pub time: u64,  // ledger timestamp when auto-release was triggered
}
```

---

### DisputeOpenedEventData

Emitted when `dispute` is called (`"Escrow"`, `"DisputeOpened"`, `escrow_id`).

```rust
pub struct DisputeOpenedEventData {
    pub caller: Address,       // mentor or learner who opened the dispute
    pub reason: Symbol,        // short reason code
    pub token_address: Address,
}
```

---

### DisputeResolvedEventData

Emitted when `resolve_dispute` completes (`"Escrow"`, `"DisputeResolved"`, `escrow_id`).

```rust
pub struct DisputeResolvedEventData {
    pub mentor_pct: u32,       // 0–100 percentage awarded to mentor
    pub mentor_amount: i128,   // tokens transferred to mentor
    pub learner_amount: i128,  // tokens returned to learner
    pub token_address: Address,
    pub time: u64,             // resolution timestamp
}
```

**Constraint:** `mentor_amount + learner_amount == original escrow.amount`.

---

### EscrowRefundedEventData

Emitted when `refund` is called (`"Escrow"`, `"Refunded"`, `escrow_id`).

```rust
pub struct EscrowRefundedEventData {
    pub learner: Address,
    pub amount: i128,
    pub token_address: Address,
}
```

---

### ReviewSubmittedEventData

Emitted when a learner submits a post-session review (`"Escrow"`, `"ReviewSubmitted"`, `escrow_id`).

```rust
pub struct ReviewSubmittedEventData {
    pub caller: Address,  // the learner
    pub reason: Symbol,   // review text or category symbol
    pub mentor: Address,
}
```

---

## Dispute Evidence Types

### EvidenceItem

**File:** `contracts/dispute_evidence/src/lib.rs`

A single piece of off-chain evidence attached to a disputed escrow.

```rust
pub struct EvidenceItem {
    pub submitter: Address,    // mentor or learner
    pub evidence_ref: Symbol,  // off-chain reference (e.g. IPFS CID)
    pub submitted_at: u64,     // ledger timestamp
}
```

| Field | Type | Constraint | Description |
|-------|------|-----------|-------------|
| `submitter` | `Address` | must be mentor or learner | Party who submitted the evidence |
| `evidence_ref` | `Symbol` | ≤ 32 chars | Reference to off-chain document (IPFS CID, URL hash, etc.) |
| `submitted_at` | `u64` | unix seconds | Ledger timestamp at submission |

**Constraints:**
- Maximum **5** items per escrow (`MAX_EVIDENCE_ITEMS`).
- Must be submitted within **48 hours** of `session_end_time` (configurable via `WindowSecs`).
- Only submittable while escrow status is `Disputed`.

**Usage Example:**
```rust
// Submit IPFS evidence reference
client.submit_evidence(
    &disputed_escrow_id,
    &mentor_address,
    &Symbol::new(&env, "QmXyzAbcHash123"),
);

let count = client.get_evidence_count(&disputed_escrow_id);
assert!(count <= 5);
```

---

## Signature / Meta-Transaction Types

**File:** `contracts/shared/src/sig_validation.rs`

### MetaTxAction

Discriminant identifying the operation being authorised in a meta-transaction.
Including this in the signed payload prevents cross-function replay attacks.

```rust
pub enum MetaTxAction {
    DeployEscrow     = 0,
    ReleaseEscrow    = 1,
    CancelSubscription = 2,
    ClaimVested      = 3,
}
```

| Variant | Value | Authorized Operation |
|---------|-------|---------------------|
| `DeployEscrow` | 0 | Deploy a new escrow on behalf of a learner |
| `ReleaseEscrow` | 1 | Release escrow funds on behalf of the learner |
| `CancelSubscription` | 2 | Cancel a subscription on behalf of the subscriber |
| `ClaimVested` | 3 | Claim vested tokens on behalf of the beneficiary |

---

### MetaTxPayload

The structured envelope that a signer must authorize for meta-transactions.
Every field is bound into the authorization, preventing all known replay vectors.

```rust
pub struct MetaTxPayload {
    pub contract_id: Address,
    pub nonce: u64,
    pub deadline: u64,
    pub action: MetaTxAction,
    pub params_hash: BytesN<32>,
}
```

| Field | Type | Constraint | Description |
|-------|------|-----------|-------------|
| `contract_id` | `Address` | must equal executing contract | Prevents cross-contract replay |
| `nonce` | `u64` | must equal stored nonce exactly | Prevents same-contract replay |
| `deadline` | `u64` | `now + 60s < deadline ≤ now + 24h` | Validity window; must be strictly greater than `now + EXPIRY_TOLERANCE_SECS` |
| `action` | `MetaTxAction` | | Prevents cross-function replay |
| `params_hash` | `BytesN<32>` | 32-byte hash | SHA-256 of ABI-encoded call parameters; prevents parameter substitution |

**Constraints:**
- `deadline` must satisfy `deadline > now + 60` (EXPIRY_TOLERANCE_SECS).
- `deadline` must satisfy `deadline ≤ now + 86400` (MAX_DEADLINE_SECS = 24h).
- Nonce is monotonically increasing; gaps are rejected.

---

### SigError

```rust
pub enum SigError {
    InvalidNonce    = 1,
    Expired         = 2,
    DeadlineTooFar  = 3,
    ContractMismatch = 4,
}
```

| Variant | Code | Meaning |
|---------|------|---------|
| `InvalidNonce` | 1 | Submitted nonce ≠ stored nonce |
| `Expired` | 2 | Deadline has passed or is too close to `now` |
| `DeadlineTooFar` | 3 | Deadline is more than 24 h in the future |
| `ContractMismatch` | 4 | `payload.contract_id` ≠ executing contract |

---

## State Machine Types

**File:** `contracts/shared/src/state_machine.rs`

### SubscriptionStatus

```rust
pub enum SubscriptionStatus {
    Trial,
    Active,
    GracePeriod,
    Paused,
    Cancelled,
    Expired,
}
```

Valid transitions:

```
Trial → Active | Cancelled
Active → GracePeriod | Paused | Cancelled
GracePeriod → Active | Expired
Paused → Active | Cancelled
```

---

### LoanStatus

```rust
pub enum LoanStatus {
    Pending,
    Active,
    Repaid,
    Defaulted,
    Cancelled,
}
```

Valid transitions:

```
Pending → Active | Cancelled
Active → Repaid | Defaulted
```

---

### ISAStatus

Income Share Agreement lifecycle.

```rust
pub enum ISAStatus {
    Pending,
    StudyPeriod,
    GracePeriod,
    Repayment,
    Completed,
    Defaulted,
}
```

Valid transitions:

```
Pending → StudyPeriod
StudyPeriod → GracePeriod
GracePeriod → Repayment
Repayment → Completed | Defaulted
```

---

## Shared Error Type

**File:** `contracts/shared/src/lib.rs`

```rust
pub enum SharedError {
    AlreadyInitialized = 1,
    NotInitialized     = 2,
    Unauthorized       = 3,
    NotFound           = 4,
    InvalidAmount      = 5,
    InvalidState       = 6,
    DuplicateEntry     = 7,
    UnsupportedOperation = 8,
    Overflow           = 9,
    Underflow          = 10,
}
```

| Code | Variant | Typical Cause |
|------|---------|---------------|
| 1 | `AlreadyInitialized` | `initialize` called twice |
| 2 | `NotInitialized` | Contract used before `initialize` |
| 3 | `Unauthorized` | Caller lacks required role |
| 4 | `NotFound` | Requested record does not exist |
| 5 | `InvalidAmount` | Amount ≤ 0 or exceeds balance |
| 6 | `InvalidState` | Operation invalid for current state |
| 7 | `DuplicateEntry` | Record already exists |
| 8 | `UnsupportedOperation` | Operation not supported in this configuration |
| 9 | `Overflow` | Arithmetic overflow |
| 10 | `Underflow` | Arithmetic underflow |

---

## Storage Key Enums

### DataKey (Escrow)

Used to address persistent storage entries within the escrow contract.

```rust
pub enum DataKey {
    Admin,
    Treasury,
    FeeBps,
    EscrowCount,
    AutoRelDelay,
    Escrow(u64),
    ApprovedToken(Address),
    // … (symbol_short keys for older entries)
}
```

| Variant | Storage Type | Description |
|---------|-------------|-------------|
| `Admin` | Persistent | Admin address |
| `Treasury` | Persistent | Treasury address receiving fees |
| `FeeBps` | Persistent | Fee in basis points (0–1000) |
| `EscrowCount` | Persistent | Auto-increment counter for escrow IDs |
| `AutoRelDelay` | Persistent | Default auto-release delay in seconds |
| `Escrow(id)` | Persistent | Full `Escrow` struct keyed by ID |
| `ApprovedToken(addr)` | Persistent | Boolean flag for approved SEP-41 tokens |

### DataKey (DisputeEvidence)

```rust
pub enum DataKey {
    Admin,
    EscrowContract,
    Evidence(u64),
    WindowSecs,
}
```

| Variant | Storage Type | Description |
|---------|-------------|-------------|
| `Admin` | Instance | Admin address |
| `EscrowContract` | Instance | Linked escrow contract address |
| `Evidence(id)` | Persistent | `Vec<EvidenceItem>` for the given escrow ID |
| `WindowSecs` | Instance | Evidence submission window in seconds |

---

## Type Relationships

```
Escrow
├── status: EscrowStatus ←── state machine
│     Active ──────────────┐
│     ├─ release_funds ────→ Released (terminal)
│     ├─ try_auto_release ─→ Released (terminal)
│     ├─ refund ───────────→ Refunded (terminal)
│     └─ dispute ──────────→ Disputed
│           Disputed ───────┐
│           ├─ refund ──────→ Refunded (terminal)
│           └─ resolve_dispute → Resolved (terminal)
│
├── milestones: Vec<MilestoneSpec>   (MilestoneEscrow only)
│     └── MilestoneSpec.description_hash: BytesN<32>
│
└── milestone_statuses: Vec<MilestoneStatus>   (MilestoneEscrow only)

DisputeEvidenceContract
└── Evidence(escrow_id): Vec<EvidenceItem>
      └── EvidenceItem.submitter ∈ {Escrow.mentor, Escrow.learner}

MetaTxPayload
└── action: MetaTxAction
└── params_hash: BytesN<32>  (commitment to call parameters)

SubscriptionStatus / LoanStatus / ISAStatus
└── implement StateMachine trait (is_valid_transition)
```

---

*Last updated: 2026-05-28. See `contracts/` source files for the canonical type definitions.*
