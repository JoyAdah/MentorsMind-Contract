# MentorMinds Stellar - Smart Contracts

Soroban smart contracts for the MentorMinds Stellar platform, providing secure escrow and payment functionality on the Stellar blockchain.

## 🚀 Overview

This repository contains the Soroban smart contracts that power the MentorMinds platform:

- **Escrow Contract**: Secure payment escrow for mentoring sessions
- **Multi-Sig Wallet**: Multi-signature wallet for platform administration
- **Payment Router**: Automated payment distribution and fee collection

## 📘 Documentation Hub

| Document | Purpose |
|----------|---------|
| `docs/TYPES.md` | All contract types, enums, structs with field constraints and examples |
| `docs/DEPLOYMENT_GUIDE.md` | Deployment workflow for testnet and mainnet |
| `docs/STATE_MACHINE.md` | Escrow and subscription state transition diagrams |
| `docs/INTEGRATION_GUIDE.md` | How to integrate with the escrow contract from a backend |
| `docs/API.md` | Full function reference with parameter types |
| `docs/ERRORS.md` | Error codes and remediation steps |
| `docs/TROUBLESHOOTING.md` | Common issues and fixes |
| `docs/FAQ.md` | Frequently asked questions |
| `ARCHITECTURE.md` | System architecture and contract dependency graph |
| `BENCHMARKS.md` | CPU instruction counts and performance targets |
| `SECURITY.md` | Security model and threat mitigations |

## 📋 Prerequisites

- **Rust** 1.70+ with wasm32 target
- **Soroban CLI** (latest version)
- **Stellar Account** (testnet for development)
- **Node.js** 18+ (for testing scripts)

## 🛠️ Installation

### 1. Install Rust
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup target add wasm32-unknown-unknown
```

### 2. Install Soroban CLI
```bash
cargo install --locked soroban-cli
```

### 3. Configure Soroban for Testnet
```bash
soroban config network add testnet \
  --rpc-url https://soroban-testnet.stellar.org:443 \
  --network-passphrase "Test SDF Network ; September 2015"
```

### 4. Create Identity
```bash
soroban config identity generate default
```

### 5. Fund Your Account
```bash
soroban config identity address default
# Use the Stellar Laboratory to fund your testnet account
# https://laboratory.stellar.org/#account-creator?network=test
```

## 📁 Project Structure

```
mentorminds-contracts/
├── escrow/                 # Escrow smart contract
│   ├── src/
│   │   └── lib.rs         # Main contract code
│   ├── Cargo.toml
│   └── README.md
├── multisig/              # Multi-signature wallet
│   ├── src/
│   │   └── lib.rs
│   ├── Cargo.toml
│   └── README.md
├── payment-router/        # Payment distribution
│   ├── src/
│   │   └── lib.rs
│   ├── Cargo.toml
│   └── README.md
├── scripts/               # Deployment and testing scripts
│   ├── deploy.sh
│   ├── test.sh
│   └── invoke.sh
├── tests/                 # Integration tests
└── README.md
```

## 🏗️ Contracts

### 1. Escrow Contract

Manages secure payment escrow for mentoring sessions.

**Features**:
- Lock funds until session completion
- Automatic release on confirmation
- Dispute resolution mechanism
- Time-based auto-release
- Refund support for cancellations

**Core functions**:

| Function | Auth | Description |
|----------|------|-------------|
| `initialize(admin, treasury, fee_bps, approved_tokens, auto_release_delay_secs)` | — | One-time setup; `fee_bps` ≤ 1000 (10%) |
| `create_escrow(mentor, learner, amount, session_id, token, session_end_time, total_sessions)` | learner | Locks funds; returns `escrow_id` |
| `release_funds(caller, escrow_id)` | learner or admin | Pays mentor minus fee; fee → treasury |
| `release_partial(caller, escrow_id)` | learner or admin | Releases `amount / total_sessions` for one session |
| `try_auto_release(escrow_id)` | permissionless | Releases after `session_end_time + auto_release_delay` |
| `dispute(caller, escrow_id, reason)` | mentor or learner | Transitions escrow to `Disputed` |
| `resolve_dispute(escrow_id, mentor_pct)` | admin | Splits escrowed funds: `mentor_pct` % to mentor, remainder to learner |
| `refund(escrow_id)` | admin | Returns full amount to learner from `Active` or `Disputed` state |
| `get_escrow(escrow_id)` | — | Returns full `Escrow` struct |
| `get_escrows_by_mentor(mentor, page, page_size)` | — | Paginated list of mentor's escrows (max 50/page) |
| `get_escrows_by_learner(learner, page, page_size)` | — | Paginated list of learner's escrows |

**Advanced creation**:
- `create_escrow_usd(mentor, learner, usd_amount, token, total_sessions)` — oracle-priced USD escrow
- `create_escrow_with_path_payment(learner, mentor, send_asset, send_max, dest_asset, dest_amount, path, total_sessions)` — cross-asset path payment

**Fee mechanics**:
- Static fee: stored in `fee_bps` (basis points). Call `update_fee` to change.
- Dynamic fee: enabled via `set_dynamic_fee_enabled(true)`; reads MNT/USDC price from a liquidity pool and applies a tiered schedule (2–5%).
- Fee is deducted at release time; no fee on `refund` or `resolve_dispute`.

**Dispute resolution**:
1. Either party calls `dispute(caller, escrow_id, reason)`.
2. Both parties may submit off-chain evidence via the `DisputeEvidenceContract`.
3. Admin calls `resolve_dispute(escrow_id, mentor_pct)` where `mentor_pct` ∈ [0, 100].
   - `mentor_pct = 100` → full amount to mentor (equivalent to a normal release).
   - `mentor_pct = 0` → full refund to learner.
   - `mentor_pct = 50` → equal split.

### 2. Dispute Evidence Contract (`contracts/dispute_evidence`)

Allows the mentor or learner to attach off-chain evidence references to a
disputed escrow during the 48-hour submission window.

**Functions**:

| Function | Auth | Description |
|----------|------|-------------|
| `initialize(admin, escrow_contract)` | admin | One-time setup |
| `set_escrow_contract(admin, escrow_contract)` | admin | Update the linked escrow contract |
| `submit_evidence(escrow_id, submitter, evidence_ref)` | mentor or learner | Attach an off-chain reference (IPFS CID, hash) |
| `get_evidence(escrow_id)` | — | Returns all submitted evidence items |
| `get_evidence_count(escrow_id)` | — | Returns count (0–5) |

**Constraints**: max 5 items per escrow; submission window = 48 h after `session_end_time`.

### 3. Multi-Sig Wallet (`multisig`)

Multi-signature wallet for platform administration.

**Features**:
- Configurable signers and threshold
- Transaction proposal and approval
- Time-lock for delayed execution
- Emergency recovery procedures

### 4. Payment Router (`contracts/payment_router`)

Automated payment distribution and fee collection.

**Features**:
- Automatic fee calculation
- Multi-recipient payments
- Asset conversion support
- Payment batching

## 🔨 Building Contracts

### Build All Contracts
```bash
./scripts/build-all.sh
```

### Build Individual Contract
```bash
cd escrow
cargo build --target wasm32-unknown-unknown --release
```

### Optimize WASM
```bash
soroban contract optimize --wasm target/wasm32-unknown-unknown/release/escrow.wasm
```

## 🚀 Deployment

Recommended deployment path (all environments):

```bash
./scripts/deploy.sh --network testnet --identity default
./scripts/deploy.sh --network mainnet --identity production --validation-cloud-key "$VALIDATION_CLOUD_KEY"
```

Deployment details, initialization workflow, config flags, and checklists are documented in `docs/DEPLOYMENT_GUIDE.md`.

Architecture and diagram references:
- `ARCHITECTURE.md`
- `docs/diagrams/`

Escrow lifecycle and state machine details:
- `docs/STATE_MACHINE.md`
- `contracts/escrow/INVARIANTS.md`

### Deploy to Testnet
```bash
# Deploy escrow contract
cd escrow
soroban contract deploy \
  --wasm target/wasm32-unknown-unknown/release/escrow.wasm \
  --source default \
  --network testnet

# Save contract ID
export ESCROW_CONTRACT_ID=<contract-id>
```

### Initialize Contract
```bash
soroban contract invoke \
  --id $ESCROW_CONTRACT_ID \
  --source default \
  --network testnet \
  -- initialize \
  --admin <admin-address> \
  --platform_fee 5
```

## 🧪 Testing

### Run Unit Tests
```bash
cd escrow
cargo test
```

### Run Integration Tests
```bash
./scripts/test-integration.sh
```

### Invoke Contract Functions
```bash
# Create escrow
soroban contract invoke \
  --id $ESCROW_CONTRACT_ID \
  --source default \
  --network testnet \
  -- create_escrow \
  --mentor <mentor-address> \
  --learner <learner-address> \
  --amount 100 \
  --session_id "session-123"
```

## 📝 Development Workflow

1. **Write Contract**: Implement contract logic in Rust
2. **Test Locally**: Run unit tests with `cargo test`
3. **Build**: Compile to WASM with `cargo build`
4. **Optimize**: Optimize WASM size
5. **Deploy to Testnet**: Deploy and test on testnet
6. **Integration Test**: Test with backend API
7. **Audit**: Security audit before mainnet
8. **Deploy to Mainnet**: Final deployment

## 🔐 Security Considerations

- **Access Control**: Proper authorization checks
- **Reentrancy Protection**: Guard against reentrancy attacks
- **Integer Overflow**: Use checked arithmetic
- **Input Validation**: Validate all inputs
- **Emergency Pause**: Implement pause mechanism
- **Upgrade Path**: Plan for contract upgrades

## 🔄 State Machine Methodology

MentorMinds contracts use a formal state machine methodology to ensure secure and predictable state transitions.

### 📐 Principles
- **Explicit States**: All possible contract states are defined as `contracttype` enums.
- **Valid Transitions**: Only pre-defined transitions between states are permitted.
- **Shared Trait**: The `StateMachine` trait in `contracts/shared` enforces a consistent `is_valid_transition` method across all contracts.
- **Exhaustive Testing**: State machine transitions are verified by exhaustive tests in `tests/state_machine_tests.rs`, covering every possible (from, to) state pair.

### 📋 Usage Example
```rust
impl StateMachine for EscrowStatus {
    fn is_valid_transition(env: &Env, from: &Self, to: &Self) -> bool {
        match (from, to) {
            (EscrowStatus::Active, EscrowStatus::Released) => true,
            (EscrowStatus::Active, EscrowStatus::Disputed) => true,
            // ... other valid transitions
            _ => false,
        }
    }
}
```

For detailed specifications and diagrams, see [docs/state-machines.md](docs/state-machines.md).

## 🔁 Upgrade Procedure

- Build the new version to WASM
  ```bash
  cd escrow
  cargo build --target wasm32-unknown-unknown --release
  ```
- Upload the new WASM artifact
  ```bash
  soroban contract upload \
    --source default \
    --network testnet \
    --wasm target/wasm32-unknown-unknown/release/escrow.wasm
  ```
- Invoke the contract’s admin-only upgrade entrypoint to switch code at the same contract ID
  - Use the on-chain upgrade mechanism recommended in Soroban’s guide
  - Do not call initialize again; the initialization guard prevents re-initialization
- Verify existing escrows remain readable and new fields default correctly
  - `dispute_reason` defaults to empty
  - `resolved_at` defaults to `0`
  - `auto_release_delay` uses the configured stored value or the 72h default
- Validate new functions on old records
  - Call `dispute`, `resolve_dispute`, and `try_auto_release` on pre-upgrade escrows

Reference: Upgrading Wasm bytecode for a deployed contract (Stellar Docs)

## 📊 Gas Optimization

- Minimize storage operations
- Use efficient data structures
- Batch operations when possible
- Optimize WASM size
- Cache frequently accessed data

## 🔍 Monitoring

### Check Contract Balance
```bash
soroban contract invoke \
  --id $ESCROW_CONTRACT_ID \
  --network testnet \
  -- get_balance
```

### View Contract Events
```bash
soroban events --id $ESCROW_CONTRACT_ID --network testnet
```

## 📚 Resources

- [Soroban Documentation](https://soroban.stellar.org/docs)
- [Soroban Examples](https://github.com/stellar/soroban-examples)
- [Stellar Laboratory](https://laboratory.stellar.org/)
- [Soroban Discord](https://discord.gg/stellardev)

## 🚧 Development Status

- [x] Project setup
- [ ] Escrow contract implementation
- [ ] Multi-sig wallet implementation
- [ ] Payment router implementation
- [ ] Unit tests
- [ ] Integration tests
- [ ] Security audit
- [ ] Testnet deployment
- [ ] Mainnet deployment

## 🤝 Contributing

1. Fork the repository
2. Create a feature branch
3. Write tests for new features
4. Ensure all tests pass
5. Submit a pull request

## 📄 License

MIT License - see LICENSE file for details

## 🆘 Support

For issues and questions:
- Check troubleshooting first: `docs/TROUBLESHOOTING.md`
- Check common questions: `docs/FAQ.md`
- Create an issue on GitHub with command, network, logs, and commit SHA
- Join Stellar Discord
- Check Soroban documentation

---

**Status**: 🟡 In Development

Built with Rust and Soroban for the Stellar blockchain
