use crate::model::{bytes, MAX};
use crate::{budget, ensure, Action, Command, Error, Operation, Outcome, Phase::*, Result};
use rusqlite::{params, Connection};

const MAX_ATTEMPTS: u32 = 3;
const OBSERVATION_TTL: i64 = 10;

impl Operation {
    fn wire(&self) -> Result<&crate::Wire> {
        self.wire.as_ref().ok_or(Error::Rejected("missing_wire"))
    }
    pub(crate) fn advance(
        &mut self,
        db: &Connection,
        request: &Command,
        balance: &budget::Budget,
        now: i64,
    ) -> Result<()> {
        let i = &self.intent;
        let live = now < i.expires_at;
        match request {
            Command::Validate { .. } if self.phase == Proposed && live => self.phase = Validated,
            Command::Reserve { .. } if self.phase == Validated && live => {
                balance.reserve(db, self)?;
                self.phase = Reserved;
            }
            Command::Expire { .. } if !live && self.attempt == 0 => self.release_unsent(db)?,
            Command::Uncertain { attempt, .. }
                if self.phase == Submitted && self.attempt == *attempt =>
            {
                self.phase = ReconciliationRequired;
            }
            Command::Authorize { statement, .. } => match &statement.action {
                Action::Approve {} if self.phase == Reserved && live => self.phase = Approved,
                Action::Cancel {} if self.attempt == 0 => self.release_unsent(db)?,
                Action::Signed { wire } if self.phase == Approved && live => {
                    bytes::<64>(&wire.tx_signature)?;
                    bytes::<32>(&wire.wire_sha256)?;
                    ensure(
                        (1..=MAX).contains(&wire.last_valid_height),
                        "invalid_validity",
                    )?;
                    ensure(
                        db.execute(
                            "INSERT INTO signatures VALUES(?1,?2) ON CONFLICT DO NOTHING",
                            params![wire.tx_signature, self.id],
                        )? == 1,
                        "reused_signature",
                    )?;
                    self.wire = Some(wire.clone());
                    self.phase = Signed;
                }
                Action::Dispatch {
                    wire_sha256,
                    attempt,
                } if matches!(self.phase, Signed | RetryReady) && live => {
                    ensure(
                        self.wire()?.wire_sha256 == *wire_sha256
                            && *attempt == self.attempt + 1
                            && *attempt <= MAX_ATTEMPTS,
                        "dispatch_mismatch",
                    )?;
                    if self.attempt > 0 {
                        ensure(
                            self.retry_until.is_some_and(|t| now < t),
                            "stale_observation",
                        )?;
                    }
                    self.attempt = *attempt;
                    self.submitted_at = Some(now);
                    self.retry_until = None;
                    // Commit before the authorized transport can see a send permit.
                    self.phase = Submitted;
                }
                Action::Absent {
                    tx_signature,
                    attempt,
                    vault_nonce,
                    block_height,
                    observed_at,
                } if matches!(self.phase, Submitted | ReconciliationRequired | RetryReady)
                    && live =>
                {
                    let wire = self.wire()?;
                    ensure(
                        *attempt == self.attempt
                            && *attempt < MAX_ATTEMPTS
                            && *tx_signature == wire.tx_signature
                            && *vault_nonce == i.nonce - 1
                            && (1..=wire.last_valid_height).contains(block_height)
                            && self.submitted_at.is_some_and(|time| *observed_at >= time)
                            && *observed_at <= now
                            && *observed_at > now - OBSERVATION_TTL,
                        "retry_unsafe",
                    )?;
                    let until = observed_at + OBSERVATION_TTL;
                    ensure(
                        self.retry_until.is_none_or(|prior| prior < until),
                        "stale_observation",
                    )?;
                    self.retry_until = Some(until);
                    self.phase = RetryReady;
                }
                Action::Settle { receipt: r } if self.attempt > 0 => {
                    ensure(
                        r.tx_signature == self.wire()?.tx_signature
                            && (1..=MAX).contains(&r.finalized_slot)
                            && (0..=i.fee_cap_lamports).contains(&r.fee_lamports),
                        "receipt_mismatch",
                    )?;
                    let phase = match r.outcome {
                        Outcome::Paid if r.vault_nonce == i.nonce && r.amount == i.amount => {
                            Finalized
                        }
                        Outcome::Rejected if r.vault_nonce == i.nonce - 1 && r.amount == 0 => {
                            Failed
                        }
                        _ => return Err(Error::Rejected("replay_state_mismatch")),
                    };
                    budget::finish(db, self, r.amount, r.fee_lamports)?;
                    self.retry_until = None;
                    if phase == Failed {
                        db.execute("DELETE FROM nonces WHERE id=?1", [&self.id])?;
                    }
                    self.receipt = Some(r.clone());
                    self.phase = phase;
                }
                _ => return Err(Error::Rejected("unauthorized_transition")),
            },
            _ => return Err(Error::Rejected("invalid_transition")),
        }
        Ok(())
    }

    fn release_unsent(&mut self, db: &Connection) -> Result<()> {
        if self.phase.holds() {
            budget::finish(db, self, 0, 0)?;
            // No permit was issued. A different intent may now claim this nonce.
            db.execute("DELETE FROM nonces WHERE id=?1", [&self.id])?;
        }
        self.phase = Failed;
        Ok(())
    }
}
