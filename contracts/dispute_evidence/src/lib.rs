//! Dispute Evidence Contract
//!
//! Allows the mentor or learner to attach off-chain evidence references to a
//! disputed escrow during a bounded submission window. An admin then uses
//! the evidence to inform the final `resolve_dispute` call on the escrow.
//!
//! # Workflow
//! 1. Learner or mentor opens a dispute on the escrow contract.
//! 2. Either party calls [`DisputeEvidenceContract::submit_evidence`] with a
//!    `Symbol` pointing to an off-chain document (e.g. IPFS CID, URL hash).
//! 3. After the window closes or both parties submit, the admin resolves the
//!    escrow via `EscrowContract::resolve_dispute`.
#![no_std]

use soroban_sdk::{
    contract, contractclient, contracterror, contractimpl, contracttype, Address, Env, Symbol, Vec,
};

/// Evidence submission window: 48 hours after `session_end_time`.
const DEFAULT_WINDOW_SECS: u64 = 48 * 60 * 60;
/// Maximum number of evidence items that can be submitted per escrow.
const MAX_EVIDENCE_ITEMS: u32 = 5;

/// Mirrors the escrow lifecycle states from the main escrow contract.
/// Used here to validate that evidence can only be submitted while disputed.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EscrowStatus {
    /// Funds are locked and the session is ongoing.
    Active,
    /// Funds have been released to the mentor.
    Released,
    /// A dispute has been opened; evidence submission is now allowed.
    Disputed,
    /// Funds were refunded to the learner.
    Refunded,
    /// Dispute was resolved by admin arbitration.
    Resolved,
}

/// Minimal escrow view fetched from the escrow contract to validate submissions.
/// Fields not used by this contract are still present to satisfy the cross-contract ABI.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Escrow {
    /// Unique escrow identifier.
    pub id: u64,
    /// The mentor who provides the service.
    pub mentor: Address,
    /// The learner who funds the escrow.
    pub learner: Address,
    /// Gross amount locked in the escrow (in token's smallest unit).
    pub amount: i128,
    /// Opaque session identifier.
    pub session_id: Symbol,
    /// Current lifecycle state.
    pub status: EscrowStatus,
    /// Unix timestamp (seconds) when the escrow was created.
    pub created_at: u64,
    /// SEP-41 token held by the escrow.
    pub token_address: Address,
    /// Accumulated platform fee (0 until released).
    pub platform_fee: i128,
    /// Net amount sent to mentor after fees (0 until released).
    pub net_amount: i128,
    /// Unix timestamp (seconds) when the session ends; gates auto-release and evidence window.
    pub session_end_time: u64,
    /// Seconds after `session_end_time` before auto-release may fire.
    pub auto_release_delay: u64,
    /// Short reason symbol set when a dispute was opened.
    pub dispute_reason: Symbol,
    /// Unix timestamp (seconds) when `resolve_dispute` was called (0 until resolved).
    pub resolved_at: u64,
    /// USD value of the escrow at creation (0 if not a USD-pegged escrow).
    pub usd_amount: i128,
    /// Token amount quoted at creation for USD-pegged escrows.
    pub quoted_token_amount: i128,
    /// Source asset for path-payment escrows.
    pub send_asset: Address,
    /// Destination asset for path-payment escrows.
    pub dest_asset: Address,
    /// Total number of sessions covered by this escrow.
    pub total_sessions: u32,
    /// Number of sessions that have been individually released.
    pub sessions_completed: u32,
}

/// A single piece of evidence attached to a disputed escrow.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceItem {
    /// Address of the party (mentor or learner) who submitted this evidence.
    pub submitter: Address,
    /// Off-chain reference — typically an IPFS CID, content hash, or URL hash (≤ 32 chars).
    pub evidence_ref: Symbol,
    /// Ledger timestamp (seconds) when the evidence was submitted.
    pub submitted_at: u64,
}

/// Storage key variants used by this contract.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeResolution {
    pub arbitrator: Address,
    pub release_to_mentor: bool,
    pub note: Symbol,
    pub resolved_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    /// The admin address authorized to configure this contract.
    Admin,
    /// Address of the escrow contract queried for state validation.
    EscrowContract,
    /// Per-escrow evidence list; keyed by escrow ID.
    Evidence(u64),
    Resolution(u64),
    /// Configurable evidence submission window (seconds). Defaults to 48 h.
    WindowSecs,
}

/// Trait implemented by the escrow contract; used here for cross-contract calls.
#[contractclient(name = "EscrowContractClient")]
pub trait EscrowContractTrait {
    fn get_escrow(env: Env, escrow_id: u64) -> Escrow;
}

/// Errors returned by the dispute evidence contract.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    /// `initialize` was called more than once.
    AlreadyInitialized = 1,
    /// Caller is not the admin or is not the mentor/learner of the escrow.
    Unauthorized = 2,
    /// The escrow is not in `Disputed` state.
    InvalidEscrowState = 3,
    /// The 48-hour evidence submission window has closed.
    EvidenceWindowClosed = 4,
    /// The per-escrow evidence cap (5 items) has been reached.
    EvidenceLimitReached = 5,
    AlreadyResolved = 6,
}

/// On-chain dispute evidence registry linked to the main escrow contract.
#[contract]
pub struct DisputeEvidenceContract;

#[contractimpl]
impl DisputeEvidenceContract {
    /// Initialize the contract.
    ///
    /// Must be called exactly once before any other function.
    /// Sets the admin, links to the escrow contract, and applies the default
    /// 48-hour evidence submission window.
    ///
    /// # Parameters
    /// - `admin`: address that is authorized to reconfigure this contract.
    /// - `escrow_contract`: address of the deployed escrow contract used for
    ///   cross-contract state lookups.
    ///
    /// # Errors
    /// - [`Error::AlreadyInitialized`] — called more than once.
    pub fn initialize(env: Env, admin: Address, escrow_contract: Address) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(Error::AlreadyInitialized);
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage()
            .instance()
            .set(&DataKey::EscrowContract, &escrow_contract);
        env.storage()
            .instance()
            .set(&DataKey::WindowSecs, &DEFAULT_WINDOW_SECS);
        Ok(())
    }

    /// Update the linked escrow contract address (admin only).
    ///
    /// Useful when the escrow contract is upgraded or migrated to a new address.
    ///
    /// # Parameters
    /// - `admin`: the current admin address (must pass `require_auth`).
    /// - `escrow_contract`: new escrow contract address.
    ///
    /// # Errors
    /// - [`Error::Unauthorized`] — caller is not the stored admin.
    pub fn set_escrow_contract(
        env: Env,
        admin: Address,
        escrow_contract: Address,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        env.storage()
            .instance()
            .set(&DataKey::EscrowContract, &escrow_contract);
        Ok(())
    }

    /// Submit a piece of off-chain evidence for a disputed escrow.
    ///
    /// Either the mentor or the learner of the escrow may call this function.
    /// Evidence must be submitted within `window_secs` of `session_end_time`.
    ///
    /// # Parameters
    /// - `escrow_id`: ID of the disputed escrow.
    /// - `submitter`: address of the party submitting evidence (mentor or learner).
    /// - `evidence_ref`: off-chain reference, e.g. an IPFS CID or content hash
    ///   encoded as a Symbol (max 32 characters).
    ///
    /// # Errors
    /// - [`Error::InvalidEscrowState`] — escrow is not currently `Disputed`.
    /// - [`Error::Unauthorized`] — `submitter` is neither the mentor nor the learner.
    /// - [`Error::EvidenceWindowClosed`] — submission window has elapsed.
    /// - [`Error::EvidenceLimitReached`] — the 5-item cap has been reached.
    ///
    /// # Events
    /// Emits `("evidence_submitted", escrow_id)` with the [`EvidenceItem`] as payload.
    ///
    /// # Example
    /// ```ignore
    /// client.submit_evidence(&escrow_id, &mentor_address, &Symbol::new(&env, "QmXyz..."));
    /// ```
    pub fn submit_evidence(
        env: Env,
        escrow_id: u64,
        submitter: Address,
        evidence_ref: Symbol,
    ) -> Result<(), Error> {
        submitter.require_auth();
        let escrow = Self::load_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::InvalidEscrowState);
        }
        if submitter != escrow.mentor && submitter != escrow.learner {
            return Err(Error::Unauthorized);
        }

        let window_secs: u64 = env
            .storage()
            .instance()
            .get(&DataKey::WindowSecs)
            .unwrap_or(DEFAULT_WINDOW_SECS);
        if env.ledger().timestamp() > escrow.session_end_time.saturating_add(window_secs) {
            return Err(Error::EvidenceWindowClosed);
        }

        let key = DataKey::Evidence(escrow_id);
        let mut evidence: Vec<EvidenceItem> = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or(Vec::new(&env));
        if evidence.len() >= MAX_EVIDENCE_ITEMS {
            return Err(Error::EvidenceLimitReached);
        }

        let item = EvidenceItem {
            submitter: submitter.clone(),
            evidence_ref: evidence_ref.clone(),
            submitted_at: env.ledger().timestamp(),
        };
        evidence.push_back(item.clone());
        env.storage().persistent().set(&key, &evidence);
        env.events()
            .publish((Symbol::new(&env, "evidence_submitted"), escrow_id), item);
        Ok(())
    }

    /// Return all evidence items submitted for the given escrow.
    ///
    /// Returns an empty vector if no evidence has been submitted yet.
    ///
    /// # Parameters
    /// - `escrow_id`: ID of the escrow whose evidence to retrieve.
    ///
    /// # Returns
    /// A `Vec<EvidenceItem>` ordered by submission time (oldest first).
    pub fn get_evidence(env: Env, escrow_id: u64) -> Vec<EvidenceItem> {
        env.storage()
            .persistent()
            .get(&DataKey::Evidence(escrow_id))
            .unwrap_or(Vec::new(&env))
    }

    /// Return the number of evidence items submitted for the given escrow.
    ///
    /// Equivalent to `get_evidence(escrow_id).len()` but avoids deserializing
    /// each item when only the count is needed.
    ///
    /// # Parameters
    /// - `escrow_id`: ID of the escrow to check.
    ///
    /// # Returns
    /// Count of submitted evidence items (0–[`MAX_EVIDENCE_ITEMS`]).
    pub fn get_evidence_count(env: Env, escrow_id: u64) -> u32 {
        Self::get_evidence(env, escrow_id).len()
    }

    pub fn submit_resolution(
        env: Env,
        escrow_id: u64,
        arbitrator: Address,
        release_to_mentor: bool,
        note: Symbol,
    ) -> Result<(), Error> {
        arbitrator.require_auth();
        let escrow = Self::load_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::InvalidEscrowState);
        }

        let key = DataKey::Resolution(escrow_id);
        if env.storage().persistent().has(&key) {
            return Err(Error::AlreadyResolved);
        }

        let resolution = DisputeResolution {
            arbitrator: arbitrator.clone(),
            release_to_mentor,
            note,
            resolved_at: env.ledger().timestamp(),
        };
        env.storage().persistent().set(&key, &resolution);
        env.events().publish(
            (Symbol::new(&env, "dispute_resolved"), escrow_id),
            resolution,
        );
        Ok(())
    }

    pub fn get_resolution(env: Env, escrow_id: u64) -> DisputeResolution {
        env.storage()
            .persistent()
            .get(&DataKey::Resolution(escrow_id))
            .expect("resolution not found")
    }

    fn require_admin(env: &Env, admin: &Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Unauthorized)?;
        if stored_admin != *admin {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }

    fn load_escrow(env: &Env, escrow_id: u64) -> Escrow {
        let escrow_contract: Address = env
            .storage()
            .instance()
            .get(&DataKey::EscrowContract)
            .expect("escrow contract not configured");
        EscrowContractClient::new(env, &escrow_contract).get_escrow(&escrow_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::{contractimpl, testutils::{Address as _, Events}, IntoVal, TryFromVal};

    #[contract]
    struct MockEscrow;

    #[contractimpl]
    impl MockEscrow {
        pub fn get_escrow(env: Env, escrow_id: u64) -> Escrow {
            Escrow {
                id: escrow_id,
                mentor: Address::generate(&env),
                learner: Address::generate(&env),
                amount: 100,
                session_id: Symbol::new(&env, "sess"),
                status: EscrowStatus::Disputed,
                created_at: env.ledger().timestamp(),
                token_address: Address::generate(&env),
                platform_fee: 0,
                net_amount: 0,
                session_end_time: env.ledger().timestamp(),
                auto_release_delay: 0,
                dispute_reason: Symbol::new(&env, "late"),
                resolved_at: 0,
                usd_amount: 0,
                quoted_token_amount: 100,
                send_asset: Address::generate(&env),
                dest_asset: Address::generate(&env),
                total_sessions: 1,
                sessions_completed: 0,
            }
        }
    }

    #[test]
    fn stores_evidence_until_cap() {
        let env = Env::default();
        env.mock_all_auths();

        let escrow_contract = env.register_contract(None, MockEscrow);
        let contract_id = env.register_contract(None, DisputeEvidenceContract);
        let client = DisputeEvidenceContractClient::new(&env, &contract_id);
        let admin = Address::generate(&env);

        client.initialize(&admin, &escrow_contract);
        let escrow = EscrowContractClient::new(&env, &escrow_contract).get_escrow(&1);

        for evidence in ["e1", "e2", "e3", "e4", "e5"] {
            client.submit_evidence(&1, &escrow.mentor, &Symbol::new(&env, evidence));
        }

        assert_eq!(client.get_evidence_count(&1), MAX_EVIDENCE_ITEMS);
    }

    #[test]
    fn stores_dispute_resolution_once() {
    fn emits_ordered_dispute_events_with_expected_payloads() {
        let env = Env::default();
        env.mock_all_auths();

        let escrow_contract = env.register_contract(None, MockEscrow);
        let contract_id = env.register_contract(None, DisputeEvidenceContract);
        let client = DisputeEvidenceContractClient::new(&env, &contract_id);
        let admin = Address::generate(&env);
        let arbitrator = Address::generate(&env);

        client.initialize(&admin, &escrow_contract);
        client.submit_resolution(
            &1,
            &arbitrator,
            &true,
            &Symbol::new(&env, "mentor_wins"),
        );

        let stored = client.get_resolution(&1);
        assert_eq!(stored.arbitrator, arbitrator);
        assert!(stored.release_to_mentor);

        client.initialize(&admin, &escrow_contract);
        let escrow = EscrowContractClient::new(&env, &escrow_contract).get_escrow(&7);

        client.submit_evidence(&7, &escrow.mentor, &Symbol::new(&env, "proof_a"));
        client.submit_evidence(&7, &escrow.learner, &Symbol::new(&env, "proof_b"));

        let events = env.events().all();
        assert!(events.len() >= 2);

        let evidence_event = events.get(events.len() - 2).unwrap();
        assert_eq!(
            evidence_event.1,
            (Symbol::new(&env, "evidence_submitted"), 7u64).into_val(&env)
        );
        let evidence_payload = EvidenceItem::try_from_val(&env, &evidence_event.2)
            .expect("evidence payload should decode");
        assert_eq!(evidence_payload.submitter, escrow.mentor);
        assert_eq!(evidence_payload.evidence_ref, Symbol::new(&env, "proof_a"));

        let resolution_event = events.last().unwrap();
        assert_eq!(
            resolution_event.1,
            (Symbol::new(&env, "evidence_submitted"), 7u64).into_val(&env)
        );
        let resolution_payload = EvidenceItem::try_from_val(&env, &resolution_event.2)
            .expect("evidence payload should decode");
        assert_eq!(resolution_payload.submitter, escrow.learner);
        assert_eq!(resolution_payload.evidence_ref, Symbol::new(&env, "proof_b"));
    }
}
