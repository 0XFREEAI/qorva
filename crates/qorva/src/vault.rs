//! Fixed two-account simulation. Only the embedding can issue a Grant.
use crate::{runtime, Diagnostic, Limits, Program, Span};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub principal: i64,
    pub source: i64,
    pub destination: i64,
    pub asset: i64,
    pub version: u64,
    pub domain: u64,
    pub budget: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Transfer,
    Inspect,
}

#[derive(Debug, Clone, Copy)]
pub struct Context {
    pub principal: i64,
    /// Trusted logical slot, supplied by the simulation host.
    pub slot: u64,
}

/// Single use, including attempts that fail. Never exposed as a guest integer.
#[derive(Debug)]
pub struct Grant {
    issuer: Arc<()>,
    policy: Policy,
    epoch: u64,
    operation: Operation,
    limit: i64,
    expires_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Balances {
    pub source: i64,
    pub destination: i64,
    pub remaining: i64,
}

impl Balances {
    pub fn total(self) -> i128 {
        i128::from(self.source) + i128::from(self.destination)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Transfer {
    pub source: i64,
    pub destination: i64,
    pub asset: i64,
    pub amount: i64,
    pub principal: i64,
    pub version: u64,
    pub domain: u64,
    pub epoch: u64,
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct Receipt {
    pub value: i64,
    pub balances: Balances,
    pub event: Option<Transfer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    BudgetReserved,
    Debited,
    Credited,
    EventStaged,
    BeforeCommit,
}

#[derive(Debug)]
pub struct Vault {
    id: Arc<()>,
    policy: Policy,
    epoch: u64,
    balances: Balances,
    events: Vec<Transfer>,
}

impl Vault {
    pub fn new(policy: Policy, source: i64, destination: i64) -> Result<Self, &'static str> {
        if policy.source == policy.destination {
            return Err("account identities must differ");
        }
        if source < 0 || destination < 0 || policy.budget < 0 {
            return Err("negative balance or allowance");
        }
        Ok(Self {
            id: Arc::new(()),
            policy,
            epoch: 0,
            balances: Balances {
                source,
                destination,
                remaining: policy.budget,
            },
            events: Vec::new(),
        })
    }
    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }
    pub(crate) fn current_policy(&self) -> Policy {
        self.policy
    }

    /// The managed profile validates the proposal under exclusive access.
    /// There is no balance, allowance, or history write during publication.
    pub(crate) fn publish_version(&mut self, next: u64, epoch: u64) {
        self.policy.version = next;
        self.epoch = epoch;
    }
    pub fn balances(&self) -> Balances {
        self.balances
    }
    pub fn events(&self) -> &[Transfer] {
        &self.events
    }
    pub fn issue(&self, operation: Operation, limit: i64, expires_at: u64) -> Grant {
        Grant {
            issuer: Arc::clone(&self.id),
            policy: self.policy,
            epoch: self.epoch,
            operation,
            limit,
            expires_at,
        }
    }
    pub fn revoke_all(&mut self) -> Result<(), &'static str> {
        self.epoch = self
            .epoch
            .checked_add(1)
            .ok_or("revocation epoch exhausted")?;
        Ok(())
    }
    pub fn advance_version(&mut self, version: u64) -> Result<(), &'static str> {
        if version <= self.policy.version {
            return Err("policy version must increase");
        }
        self.policy.version = version;
        Ok(())
    }

    pub fn execute(
        &mut self,
        program: &Program,
        grant: Grant,
        context: Context,
        limits: Limits,
    ) -> Result<Receipt, Diagnostic> {
        self.execute_with_cancel(program, grant, context, limits, |_| false)
    }

    /// Checkpoints expose only the stage. Returning true cancels before publication.
    pub fn execute_with_cancel(
        &mut self,
        program: &Program,
        grant: Grant,
        context: Context,
        limits: Limits,
        cancel: impl FnMut(Stage) -> bool,
    ) -> Result<Receipt, Diagnostic> {
        self.execute_inner(program, grant, context, limits, cancel, None)
    }

    pub(crate) fn execute_inner(
        &mut self,
        program: &Program,
        grant: Grant,
        context: Context,
        limits: Limits,
        mut cancel: impl FnMut(Stage) -> bool,
        permissions: Option<&[bool]>,
    ) -> Result<Receipt, Diagnostic> {
        if program.ast.guarded() && permissions.is_none() {
            return Err(Diagnostic::new(
                "R_AUTH_REQUIRED",
                "guarded programs require strict policy admission",
                Span { start: 0, end: 0 },
            ));
        }
        let entry = program
            .ast
            .functions
            .iter()
            .find(|f| f.name == "main")
            .unwrap();
        let span = entry.span;
        let mut tx = self.begin(program, grant, context, Some(&mut cancel))?;
        let result = runtime::simulate(&program.ast, limits, &mut tx, permissions)?;
        self.finish(tx, result, span)
    }

    pub(crate) fn begin<'a>(
        &self,
        program: &Program,
        grant: Grant,
        context: Context,
        cancel: Option<&'a mut dyn FnMut(Stage) -> bool>,
    ) -> Result<Transaction<'a>, Diagnostic> {
        let entry = program
            .ast
            .functions
            .iter()
            .find(|f| f.name == "main")
            .unwrap();
        let span = entry.span;
        if entry.params.is_empty() {
            return Err(Diagnostic::new(
                "R_PROFILE",
                "simulation requires main(cap: Cap) -> Result",
                span,
            ));
        }
        if !Arc::ptr_eq(&grant.issuer, &self.id) || grant.policy.domain != self.policy.domain {
            return Err(Diagnostic::new(
                "R_ISSUER",
                "grant belongs to a different vault or domain",
                span,
            ));
        }
        if grant.policy != self.policy {
            return Err(Diagnostic::new("R_POLICY", "stale grant policy", span));
        }
        if grant.epoch != self.epoch {
            return Err(Diagnostic::new("R_REVOKED", "grant was revoked", span));
        }
        if context.principal != self.policy.principal {
            return Err(Diagnostic::new(
                "R_PRINCIPAL",
                "principal outside grant scope",
                span,
            ));
        }
        if context.slot >= grant.expires_at {
            return Err(Diagnostic::new("R_EXPIRED", "grant expired", span));
        }
        Ok(Transaction {
            grant,
            balances: self.balances,
            event: None,
            used: false,
            cancel,
        })
    }
    pub(crate) fn finish(
        &mut self,
        mut tx: Transaction<'_>,
        result: Result<i64, i64>,
        span: Span,
    ) -> Result<Receipt, Diagnostic> {
        if !Arc::ptr_eq(&self.id, &tx.grant.issuer)
            || self.policy != tx.grant.policy
            || self.epoch != tx.grant.epoch
        {
            return Err(Diagnostic::new(
                "R_STALE",
                "vault changed before publication",
                span,
            ));
        }
        let value = result.map_err(|code| {
            Diagnostic::new("G_ERR", format!("guest returned err({code})"), span)
        })?;
        tx.validate(self.balances, span)?;
        tx.checkpoint(Stage::BeforeCommit, span)?;
        // Only this section publishes. There are no fallible guest steps after it.
        if let Some(event) = tx.event {
            self.events.push(event);
        }
        self.balances = tx.balances;
        Ok(Receipt {
            value,
            balances: self.balances,
            event: tx.event,
        })
    }
}

/// No public or guest constructor, copying or serialization.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Asset(i64);

pub(crate) struct Transaction<'a> {
    grant: Grant,
    balances: Balances,
    event: Option<Transfer>,
    used: bool,
    cancel: Option<&'a mut dyn FnMut(Stage) -> bool>,
}

impl Transaction<'_> {
    fn checkpoint(&mut self, stage: Stage, span: Span) -> Result<(), Diagnostic> {
        if self.cancel.as_mut().is_some_and(|cancel| cancel(stage)) {
            return Err(Diagnostic::new(
                "R_CANCELLED",
                format!("cancelled at {stage:?}"),
                span,
            ));
        }
        Ok(())
    }
    pub(crate) fn withdraw(
        &mut self,
        source: i64,
        asset: i64,
        amount: i64,
        span: Span,
    ) -> Result<Asset, Diagnostic> {
        let policy = self.grant.policy;
        if self.used || self.grant.operation != Operation::Transfer {
            return Err(Diagnostic::new(
                "R_OPERATION",
                "grant cannot authorize this transfer",
                span,
            ));
        }
        if source != policy.source {
            return Err(Diagnostic::new(
                "R_SOURCE",
                "source outside grant scope",
                span,
            ));
        }
        if asset != policy.asset {
            return Err(Diagnostic::new(
                "R_ASSET",
                "asset outside grant scope",
                span,
            ));
        }
        if amount <= 0 || amount > self.grant.limit {
            return Err(Diagnostic::new(
                "R_AMOUNT",
                "amount must be positive and within the grant",
                span,
            ));
        }
        if amount > self.balances.remaining {
            return Err(Diagnostic::new(
                "R_BUDGET",
                "cumulative allowance exhausted",
                span,
            ));
        }
        if amount > self.balances.source {
            return Err(Diagnostic::new(
                "R_FUNDS",
                "insufficient simulated funds",
                span,
            ));
        }
        self.used = true;
        self.balances.remaining -= amount;
        self.checkpoint(Stage::BudgetReserved, span)?;
        self.balances.source -= amount;
        self.checkpoint(Stage::Debited, span)?;
        Ok(Asset(amount))
    }

    pub(crate) fn deposit(
        &mut self,
        asset: Asset,
        destination: i64,
        span: Span,
    ) -> Result<i64, Diagnostic> {
        let p = self.grant.policy;
        if destination != p.destination {
            return Err(Diagnostic::new(
                "R_DESTINATION",
                "destination outside grant scope",
                span,
            ));
        }
        let Asset(amount) = asset;
        self.balances.destination = self
            .balances
            .destination
            .checked_add(amount)
            .ok_or_else(|| Diagnostic::new("R_OVERFLOW", "destination balance overflow", span))?;
        self.checkpoint(Stage::Credited, span)?;
        self.event = Some(Transfer {
            source: p.source,
            destination,
            asset: p.asset,
            amount,
            principal: p.principal,
            version: p.version,
            domain: p.domain,
            epoch: self.grant.epoch,
        });
        self.checkpoint(Stage::EventStaged, span)?;
        Ok(amount)
    }

    fn validate(&self, before: Balances, span: Span) -> Result<(), Diagnostic> {
        let after = self.balances;
        let amount = self.event.map_or(0, |e| e.amount);
        let p = self.grant.policy;
        let invalid_event = self.event.is_some_and(|event| {
            self.grant.operation != Operation::Transfer
                || event.amount <= 0
                || event.amount > self.grant.limit
                || event.source != p.source
                || event.destination != p.destination
                || event.asset != p.asset
                || event.principal != p.principal
                || event.version != p.version
                || event.domain != p.domain
                || event.epoch != self.grant.epoch
        });
        if invalid_event
            || after.source < 0
            || after.remaining < 0
            || self.used != self.event.is_some()
            || before.total() != after.total()
            || before.source.checked_sub(amount) != Some(after.source)
            || before.destination.checked_add(amount) != Some(after.destination)
            || before.remaining.checked_sub(amount) != Some(after.remaining)
        {
            return Err(Diagnostic::new(
                "R_CONSERVATION",
                "inconsistent simulated transfer",
                span,
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_guard_rejects_inconsistent_staging_independently_of_guest_checks() {
        let p = Policy {
            source: 11,
            destination: 12,
            principal: 42,
            asset: 4,
            budget: 10,
            version: 7,
            domain: 8,
        };
        let vault = Vault::new(p, 10, 0).unwrap();
        let before = vault.balances();
        let span = Span { start: 0, end: 0 };
        let mut tx = Transaction {
            grant: vault.issue(Operation::Transfer, 5, 20),
            balances: before,
            event: None,
            used: false,
            cancel: None,
        };
        let funds = tx.withdraw(11, 4, 5, span).unwrap();
        assert_eq!(
            tx.validate(before, span).unwrap_err().code,
            "R_CONSERVATION"
        );
        tx.deposit(funds, 12, span).unwrap();
        tx.validate(before, span).unwrap();
        let good = tx.balances;
        for balances in [
            Balances {
                destination: 6,
                ..good
            },
            Balances {
                remaining: 10,
                ..good
            },
            Balances {
                source: 6,
                destination: 4,
                ..good
            },
        ] {
            tx.balances = balances;
            assert_eq!(
                tx.validate(before, span).unwrap_err().code,
                "R_CONSERVATION"
            );
        }
        tx.balances = good;
        tx.event.as_mut().unwrap().destination = 99;
        assert_eq!(
            tx.validate(before, span).unwrap_err().code,
            "R_CONSERVATION"
        );
        tx.event = None;
        assert_eq!(
            tx.validate(before, span).unwrap_err().code,
            "R_CONSERVATION"
        );
        assert_eq!(vault.balances(), before);
        assert!(vault.events().is_empty());
    }
}
