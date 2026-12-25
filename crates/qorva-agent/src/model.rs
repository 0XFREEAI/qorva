use crate::{ensure, Error, Result};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX: i64 = 9_007_199_254_740_991;
pub const DOMAIN: &[u8] = b"qorva/agent/authorization/v1\0";

pub fn hash(domain: &[u8], value: &impl Serialize) -> Result<String> {
    let mut h = Sha256::new();
    h.update(domain);
    h.update(serde_json::to_vec(value)?);
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    for byte in h.finalize() {
        write!(out, "{byte:02x}").expect("write to string");
    }
    Ok(out)
}

pub fn bytes<const N: usize>(s: &str) -> Result<[u8; N]> {
    ensure(
        s.len() == 2 * N
            && s.bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "invalid_hex",
    )?;
    let mut out = [0; N];
    for (i, x) in out.iter_mut().enumerate() {
        *x = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16)
            .map_err(|_| Error::Rejected("invalid_hex"))?;
    }
    ensure(out != [0; N], "zero_identity")?;
    Ok(out)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub principal: i64,
    pub operation: String,
    pub chain: String,
    pub program: String,
    pub source: String,
    pub asset: String,
    pub destination: String,
    pub unit: String,
    pub policy_version: i64,
    pub artifact: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema: u8,
    pub scope: Scope,
    pub period_seconds: i64,
    pub limit: i64,
    pub fee_limit_lamports: i64,
    pub transfer_amount: i64,
    pub max_fee_lamports: i64,
    pub compute_units: i64,
    pub approver: String,
    pub signer: String,
    pub submitter: String,
    pub observer: String,
}

impl Policy {
    pub fn check(&self) -> Result<()> {
        let s = &self.scope;
        ensure(
            self.schema == 1
                && s.operation == "vault_transfer"
                && s.unit == "spl_raw"
                && (1..=MAX).contains(&s.principal)
                && (1..=MAX).contains(&s.policy_version),
            "unsupported_profile",
        )?;
        for id in [
            &s.chain,
            &s.program,
            &s.source,
            &s.asset,
            &s.destination,
            &s.artifact,
        ] {
            bytes::<32>(id)?;
        }
        let keys = [
            &self.approver,
            &self.signer,
            &self.submitter,
            &self.observer,
        ];
        let mut distinct = std::collections::HashSet::new();
        for key in keys {
            let k = verifier(key)?;
            ensure(!k.is_weak() && distinct.insert(key), "invalid_role")?;
        }
        ensure(
            [&s.program, &s.asset, &s.source, &s.destination]
                .into_iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                == 4,
            "aliased_account",
        )?;
        ensure(
            (60..=31_536_000).contains(&self.period_seconds)
                && (1..=MAX).contains(&self.limit)
                && (1..=self.limit).contains(&self.transfer_amount)
                && (1..=MAX).contains(&self.fee_limit_lamports)
                && (1..=self.fee_limit_lamports).contains(&self.max_fee_lamports)
                && (1..=200_000).contains(&self.compute_units),
            "bad_limits",
        )
    }
    pub fn id(&self) -> Result<String> {
        hash(b"qorva/agent/policy/v1\0", self)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    pub schema: u8,
    pub scope: Scope,
    pub nonce: i64,
    pub expires_at: i64,
    pub amount: i64,
    pub fee_cap_lamports: i64,
    pub compute_units: i64,
}

impl Intent {
    pub fn admit(&self, p: &Policy) -> Result<()> {
        ensure(
            self.schema == 1
                && self.scope == p.scope
                && self.amount == p.transfer_amount
                && self.fee_cap_lamports == p.max_fee_lamports
                && self.compute_units == p.compute_units
                && (1..=MAX).contains(&self.nonce)
                && (1..=MAX).contains(&self.expires_at),
            "intent_outside_policy",
        )
    }
    pub fn id(&self, p: &Policy) -> Result<String> {
        hash(b"qorva/agent/operation/v1\0", &(p.id()?, self))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Proposed,
    Validated,
    Reserved,
    Approved,
    Signed,
    Submitted,
    ReconciliationRequired,
    RetryReady,
    Finalized,
    Failed,
}
impl Phase {
    pub fn terminal(self) -> bool {
        matches!(self, Self::Finalized | Self::Failed)
    }
    pub fn holds(self) -> bool {
        !self.terminal() && !matches!(self, Self::Proposed | Self::Validated)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Operation {
    pub id: String,
    pub intent: Intent,
    pub phase: Phase,
    pub period: Option<i64>,
    pub attempt: u32,
    pub submitted_at: Option<i64>,
    pub wire: Option<Wire>,
    pub retry_until: Option<i64>,
    pub receipt: Option<Receipt>,
    pub sequence: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wire {
    pub tx_signature: String,
    pub wire_sha256: String,
    pub last_valid_height: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Paid,
    Rejected,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub tx_signature: String,
    pub outcome: Outcome,
    pub finalized_slot: i64,
    pub vault_nonce: i64,
    pub amount: i64,
    pub fee_lamports: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Approve {},
    Cancel {},
    Signed {
        wire: Wire,
    },
    Dispatch {
        wire_sha256: String,
        attempt: u32,
    },
    Absent {
        tx_signature: String,
        attempt: u32,
        vault_nonce: i64,
        block_height: i64,
        observed_at: i64,
    },
    Settle {
        receipt: Receipt,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Statement {
    pub id: String,
    pub action: Action,
}

fn verifier(key: &str) -> Result<VerifyingKey> {
    VerifyingKey::from_bytes(&bytes(key)?).map_err(|_| Error::Rejected("invalid_public_key"))
}
impl Statement {
    pub fn message(&self) -> Result<Vec<u8>> {
        let mut msg = DOMAIN.to_vec();
        msg.extend(serde_json::to_vec(self)?);
        Ok(msg)
    }
    pub fn verify(&self, p: &Policy, proof: &str) -> Result<()> {
        let key = match self.action {
            Action::Approve {} | Action::Cancel {} => &p.approver,
            Action::Signed { .. } => &p.signer,
            Action::Dispatch { .. } => &p.submitter,
            Action::Absent { .. } | Action::Settle { .. } => &p.observer,
        };
        let sig = Signature::from_bytes(&bytes(proof)?);
        verifier(key)?
            .verify_strict(&self.message()?, &sig)
            .map_err(|_| Error::Rejected("bad_authorization"))
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Init { policy: Box<Policy> },
    Propose { intent: Box<Intent> },
    Tick { id: String },
    Validate { id: String },
    Reserve { id: String },
    Expire { id: String },
    Uncertain { id: String, attempt: u32 },
    Authorize { statement: Statement, proof: String },
    Get { id: String },
    History { id: String },
    Budget {},
    Audit {},
    Pending { after: i64 },
}
