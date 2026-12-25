use super::{invalid, Diagnostic, Program, LIMITS};
use crate::vault::{Context, Operation, Policy, Receipt, Vault};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Model {
    pub schema_version: u32,
    pub name: String,
    pub target: String,
    pub vault: Policy,
    pub initial: Initial,
    pub domains: Vec<Domain>,
    pub rules: Vec<Rule>,
    pub state_bound: usize,
    pub scenarios: Vec<Scenario>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Initial {
    pub source: i64,
    pub destination: i64,
    pub grant_limit: i64,
    pub expires_at: u64,
    pub slot: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Domain {
    pub id: String,
    pub principal: i64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rule {
    pub name: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    threshold: Option<usize>,
    domains: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Scenario {
    pub name: String,
    decisions: Vec<Decision>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    domain: String,
    state: State,
}

#[derive(Deserialize, Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(super) enum State {
    Trusted,
    Unavailable,
    AdversaryControlled,
    Unspecified,
}

impl Scenario {
    pub fn state(&self, domain: &str) -> State {
        self.decisions
            .iter()
            .find(|d| d.domain == domain)
            .map_or(State::Unspecified, |d| d.state)
    }
}

fn names<'a>(values: impl Iterator<Item = &'a str>, max: usize) -> Result<(), Diagnostic> {
    let mut seen = BTreeSet::new();
    for v in values {
        if v.is_empty()
            || v.len() > 64
            || !v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || !seen.insert(v)
        {
            return Err(invalid("E_POLICY", "invalid or duplicate identifier"));
        }
    }
    if seen.is_empty() || seen.len() > max {
        return Err(invalid("E_POLICY", "empty or oversized policy collection"));
    }
    Ok(())
}

impl Model {
    pub fn parse(bytes: &[u8]) -> Result<Self, Diagnostic> {
        if bytes.len() > 65_536 {
            return Err(invalid("E_POLICY", "policy exceeds 65536 bytes"));
        }
        let m: Self =
            serde_json::from_slice(bytes).map_err(|e| invalid("E_POLICY", e.to_string()))?;
        // Derive also accepts positional sequences for records. Require named
        // fields and canonical value types, after the duplicate-key check above.
        let input: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| invalid("E_POLICY", e.to_string()))?;
        if input != serde_json::json!(&m) {
            return Err(invalid("E_POLICY", "noncanonical policy field shape"));
        }
        if m.schema_version != 1 {
            return Err(invalid("E_SCHEMA", "unsupported policy schema"));
        }
        if !(1..=256).contains(&m.state_bound) || m.vault.version == 0 || m.initial.grant_limit <= 0
        {
            return Err(invalid(
                "E_POLICY",
                "invalid state bound, policy version or grant limit",
            ));
        }
        m.fresh()?;
        names(std::iter::once(m.name.as_str()), 1)?;
        names(m.domains.iter().map(|d| d.id.as_str()), 8)?;
        names(m.rules.iter().map(|r| r.name.as_str()), 32)?;
        names(m.scenarios.iter().map(|s| s.name.as_str()), 16)?;
        for rule in &m.rules {
            names(rule.domains.iter().map(String::as_str), 8)?;
            for id in &rule.domains {
                m.index(id)?;
            }
            match (rule.kind.as_str(), rule.threshold) {
                ("all" | "any", None) => {}
                ("threshold", Some(k)) if (1..=rule.domains.len()).contains(&k) => {}
                ("threshold" | "all" | "any", _) => {
                    return Err(invalid("E_POLICY", "invalid guard threshold"))
                }
                _ => {} // Valid input shape, unsupported predicate.
            }
        }
        for s in &m.scenarios {
            let mut seen = BTreeSet::new();
            for d in &s.decisions {
                if !seen.insert(m.index(&d.domain)?) {
                    return Err(invalid("E_POLICY", "duplicate domain decision"));
                }
            }
        }
        Ok(m)
    }
    pub fn fresh(&self) -> Result<Vault, Diagnostic> {
        Vault::new(self.vault, self.initial.source, self.initial.destination)
            .map_err(|e| invalid("E_POLICY", e))
    }
    fn index(&self, id: &str) -> Result<usize, Diagnostic> {
        self.domains
            .iter()
            .position(|d| d.id == id)
            .ok_or_else(|| invalid("E_POLICY", "unknown credential domain"))
    }
    pub fn votes(&self, votes: &[&str]) -> Result<u16, Diagnostic> {
        let mut mask = 0;
        for v in votes {
            let bit = 1 << self.index(v)?;
            if mask & bit != 0 {
                return Err(invalid("E_VOTE", "duplicate approval domain"));
            }
            mask |= bit;
        }
        Ok(mask)
    }
    pub fn rule(&self, name: &str) -> Option<&Rule> {
        self.rules.iter().find(|r| r.name == name)
    }
    fn allows(&self, rule: &Rule, mask: u16) -> bool {
        let count = rule
            .domains
            .iter()
            .filter(|id| mask & (1 << self.index(id).expect("validated domain")) != 0)
            .count();
        match rule.kind.as_str() {
            "all" => count == rule.domains.len(),
            "any" => count > 0,
            "threshold" => count >= rule.threshold.expect("validated threshold"),
            _ => false,
        }
    }

    pub fn permissions(&self, p: &Program, mask: u16) -> Vec<bool> {
        p.ast
            .functions
            .iter()
            .map(|f| {
                f.guard
                    .as_ref()
                    .filter(|g| g.policy == self.name)
                    .and_then(|g| self.rule(&g.rule))
                    .is_some_and(|r| self.allows(r, mask))
            })
            .collect()
    }

    // Exploration, admitted execution and migration share one rule evaluator.
    pub fn attempt(&self, p: &Program, mask: u16, revoked: bool) -> Result<Receipt, Diagnostic> {
        let permissions = self.permissions(p, mask);
        let mut vault = self.fresh()?;
        let grant = vault.issue(
            Operation::Transfer,
            self.initial.grant_limit,
            self.initial.expires_at,
        );
        if revoked {
            vault.revoke_all().map_err(|e| invalid("E_POLICY", e))?;
        }
        let context = Context {
            principal: self.vault.principal,
            slot: self.initial.slot,
        };
        vault.execute_inner(p, grant, context, LIMITS, |_| false, Some(&permissions))
    }
}
