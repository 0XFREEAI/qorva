//! Single-process, policy-only migration for a reviewed, live vault.
mod diff;

use super::{digest, invalid, model::State, Review, Status, LIMITS};
use crate::{
    vault::{Balances, Context, Grant, Operation, Policy, Receipt, Transfer, Vault},
    Diagnostic,
};
pub use diff::{compare, Artifact, Difference};
use serde::Serialize;
use std::{collections::BTreeSet, sync::Arc};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub vault_id: String,
    pub artifact: Artifact,
    pub policy: Policy,
    pub balances: Balances,
    pub event_count: usize,
    pub events_sha256: String,
    pub epoch: u64,
    pub last_nonce: u64,
    pub governors: u16,
    pub revoked: u16,
    pub pending: Vec<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Intent {
    pub schema_version: u32,
    pub before: Snapshot,
    pub target: Artifact,
    pub nonce: u64,
    pub issued_at: u64,
    pub expires_at: u64,
}

/// Only an eligible transition can create a proposal. The target review
/// stays borrowed, so no replacement artifact can be supplied at commit.
pub struct Proposal<'a> {
    instance: Arc<()>,
    target: &'a Review<'a>,
    intent: Intent,
    commitment: String,
}
impl Proposal<'_> {
    pub fn intent(&self) -> &Intent {
        &self.intent
    }
    pub fn commitment(&self) -> &str {
        &self.commitment
    }
}

/// No public constructor or deserializer. This models a trusted host decision.
#[derive(Debug)]
pub struct Approval {
    instance: Arc<()>,
    commitment: String,
    approvals: u16,
}

#[derive(Debug, Serialize)]
pub struct MigrationReceipt {
    pub commitment: String,
    pub intent: Intent,
    pub approvals: u16,
    pub executed_at: u64,
    pub after: Snapshot,
}

/// An exclusive wrapper prevents the legacy version setter, arbitrary grant
/// issuance and raw M2 execution from bypassing the active review.
pub struct ManagedVault<'a> {
    instance: Arc<()>,
    label: String,
    vault: Vault,
    active: &'a Review<'a>,
    artifact: Artifact,
    governors: u16,
    revoked: u16,
    pending: BTreeSet<u64>,
    last_nonce: u64,
    slot: u64,
}

impl<'a> ManagedVault<'a> {
    pub fn open(
        label: &str,
        review: &'a Review<'a>,
        governors: &[&str],
        trust_host: bool,
    ) -> Result<Self, Diagnostic> {
        if !trust_host || !review.passed() {
            return Err(invalid(
                "E_ADMISSION",
                "trusted host and passing review required",
            ));
        }
        if label.is_empty()
            || label.len() > 64
            || !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(invalid("E_STATE", "invalid vault identifier"));
        }
        let m = &review.model;
        let electorate = m.votes(governors)?;
        let mut principals = BTreeSet::new();
        for (i, d) in m.domains.iter().enumerate() {
            if !principals.insert(d.principal) {
                return Err(invalid(
                    "E_GOVERNANCE",
                    "ambiguous principal across credential domains",
                ));
            }
            if electorate & (1 << i) == 0 {
                continue;
            }
            if m.scenarios.iter().any(|s| s.state(&d.id) != State::Trusted) {
                return Err(invalid("E_GOVERNANCE","migration domains must have distinct principals and be trusted in every source scenario"));
            }
        }
        if electorate.count_ones() < 2 {
            return Err(invalid(
                "E_GOVERNANCE",
                "at least two independent host-designated governors required",
            ));
        }
        Ok(Self {
            instance: Arc::new(()),
            label: label.into(),
            vault: m.fresh()?,
            active: review,
            artifact: Artifact::of(review),
            governors: electorate,
            revoked: 0,
            pending: BTreeSet::new(),
            last_nonce: 0,
            slot: m.initial.slot,
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            vault_id: self.label.clone(),
            artifact: self.artifact.clone(),
            policy: self.vault.current_policy(),
            balances: self.vault.balances(),
            event_count: self.vault.events().len(),
            events_sha256: digest(
                &serde_json::to_vec(self.vault.events()).expect("finite transfer records"),
            ),
            epoch: self.vault.epoch(),
            last_nonce: self.last_nonce,
            governors: self.governors,
            revoked: self.revoked,
            pending: self.pending.iter().copied().collect(),
        }
    }
    pub fn events(&self) -> &[Transfer] {
        self.vault.events()
    }
    pub fn advance_to(&mut self, slot: u64) -> Result<(), Diagnostic> {
        if slot < self.slot {
            return Err(invalid("E_CLOCK", "logical slot cannot decrease"));
        }
        self.slot = slot;
        Ok(())
    }

    /// A host obligation blocks publication. Bump the epoch on both edges
    /// so a settled obligation cannot silently revalidate an earlier proposal.
    pub fn obligation(&mut self, id: u64, pending: bool) -> Result<(), Diagnostic> {
        if self.pending.contains(&id) == pending {
            return Err(invalid("E_OBLIGATION", "duplicate or unknown obligation"));
        }
        self.vault.revoke_all().map_err(|e| invalid("E_STATE", e))?;
        if pending {
            self.pending.insert(id);
        } else {
            self.pending.remove(&id);
        }
        Ok(())
    }
    pub fn revoke(&mut self, domain: &str) -> Result<(), Diagnostic> {
        let bit = self.active.model.votes(&[domain])?;
        self.vault.revoke_all().map_err(|e| invalid("E_STATE", e))?;
        self.revoked |= bit;
        Ok(())
    }
    pub fn issue_transfer(&self) -> Grant {
        let initial = &self.active.model.initial;
        self.vault
            .issue(Operation::Transfer, initial.grant_limit, initial.expires_at)
    }
    pub fn transfer(&mut self, grant: Grant, votes: &[&str]) -> Result<Receipt, Diagnostic> {
        let m = &self.active.model;
        let mask = m.votes(votes)?;
        if mask & self.revoked != 0 {
            return Err(invalid("E_REVOKED", "revoked payment domain"));
        }
        let permissions = m.permissions(self.active.program, mask);
        let context = Context {
            principal: m.vault.principal,
            slot: self.slot,
        };
        self.vault.execute_inner(
            self.active.program,
            grant,
            context,
            LIMITS,
            |_| false,
            Some(&permissions),
        )
    }

    fn ready(&self, expires_at: u64, target: &Review<'_>) -> Result<(), Diagnostic> {
        if !self.pending.is_empty() {
            return Err(invalid("E_PENDING", "settle outstanding obligations first"));
        }
        if self.governors & self.revoked != 0 {
            return Err(invalid(
                "E_REVOKED",
                "a required migration governor is revoked",
            ));
        }
        if self.slot >= expires_at
            || expires_at
                > self
                    .active
                    .model
                    .initial
                    .expires_at
                    .min(target.model.initial.expires_at)
        {
            return Err(invalid(
                "E_EXPIRED",
                "migration deadline must be live and within both grant lifetimes",
            ));
        }
        let b = self.vault.balances();
        let initial = &self.active.model.initial;
        let spent = initial.source.checked_sub(b.source).filter(|n| *n >= 0);
        if self.vault.current_policy() != self.active.model.vault
            || spent.is_none_or(|n| {
                initial.destination.checked_add(n) != Some(b.destination)
                    || self.active.model.vault.budget.checked_sub(n) != Some(b.remaining)
            })
        {
            return Err(invalid(
                "E_STATE",
                "committed vault and reviewed policy disagree",
            ));
        }
        Ok(())
    }
    pub fn propose(
        &self,
        target: &'a Review<'a>,
        expires_at: u64,
    ) -> Result<Proposal<'a>, Diagnostic> {
        let diff = compare(self.active, target);
        if diff.status != Status::Checked {
            return Err(invalid(
                diff.blockers[0],
                "migration eligibility failed, inspect the policy diff",
            ));
        }
        self.ready(expires_at, target)?;
        let intent = Intent {
            schema_version: 1,
            before: self.snapshot(),
            target: diff.target,
            nonce: self
                .last_nonce
                .checked_add(1)
                .ok_or_else(|| invalid("E_NONCE", "migration nonce exhausted"))?,
            issued_at: self.slot,
            expires_at,
        };
        let commitment = digest(
            serde_json::json!(["qorva.migration.v1", &intent])
                .to_string()
                .as_bytes(),
        );
        Ok(Proposal {
            instance: Arc::clone(&self.instance),
            target,
            intent,
            commitment,
        })
    }
    fn validate(&self, plan: &Proposal<'_>) -> Result<(), Diagnostic> {
        if !Arc::ptr_eq(&self.instance, &plan.instance) {
            return Err(invalid("E_INSTANCE", "proposal belongs to another vault"));
        }
        if self.last_nonce.checked_add(1) != Some(plan.intent.nonce) {
            return Err(invalid(
                "E_NONCE",
                "migration nonce already consumed or out of sequence",
            ));
        }
        self.ready(plan.intent.expires_at, plan.target)?;
        if self.snapshot() != plan.intent.before {
            return Err(invalid("E_STALE", "approved source state has changed"));
        }
        Ok(())
    }
    pub fn approve(&self, plan: &Proposal<'_>, votes: &[&str]) -> Result<Approval, Diagnostic> {
        self.validate(plan)?;
        let approvals = self.active.model.votes(votes)?;
        if approvals != self.governors {
            return Err(invalid(
                "E_GOVERNANCE",
                "exact source migration electorate required",
            ));
        }
        Ok(Approval {
            instance: Arc::clone(&self.instance),
            commitment: plan.commitment.clone(),
            approvals,
        })
    }
    pub fn execute(
        &mut self,
        plan: &Proposal<'a>,
        approval: &Approval,
    ) -> Result<MigrationReceipt, Diagnostic> {
        self.execute_with_cancel(plan, approval, || false)
    }
    pub fn execute_with_cancel(
        &mut self,
        plan: &Proposal<'a>,
        approval: &Approval,
        cancel: impl FnOnce() -> bool,
    ) -> Result<MigrationReceipt, Diagnostic> {
        self.validate(plan)?;
        if !Arc::ptr_eq(&self.instance, &approval.instance)
            || plan.commitment != approval.commitment
            || approval.approvals != self.governors
        {
            return Err(invalid(
                "E_APPROVAL",
                "approval does not match this exact migration",
            ));
        }
        let mut after = plan.intent.before.clone();
        after.epoch = after
            .epoch
            .checked_add(1)
            .ok_or_else(|| invalid("E_STATE", "revocation epoch exhausted"))?;
        after.policy = plan.target.model.vault;
        after.artifact = plan.intent.target.clone();
        after.last_nonce = plan.intent.nonce;
        let artifact = after.artifact.clone();
        let receipt = MigrationReceipt {
            commitment: plan.commitment.clone(),
            intent: plan.intent.clone(),
            approvals: approval.approvals,
            executed_at: self.slot,
            after,
        };
        if cancel() {
            return Err(invalid(
                "R_CANCELLED",
                "migration cancelled before publication",
            ));
        }
        // Exclusive commit point. No callback, allocation or fallible work remains.
        self.vault
            .publish_version(receipt.after.policy.version, receipt.after.epoch);
        self.last_nonce = receipt.after.last_nonce;
        self.active = plan.target;
        self.artifact = artifact;
        Ok(receipt)
    }
}
