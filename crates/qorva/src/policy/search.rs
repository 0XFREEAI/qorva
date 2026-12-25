use super::{
    model::{Model, Scenario, State},
    Finding,
    Status::*,
};
use crate::{vault::Receipt, Diagnostic, Program};
use serde_json::{json, Value};
use std::collections::{BTreeSet, VecDeque};

/// One fixed program, issuer and initial state. Identical approval sets have
/// identical behavior regardless of which scenario provided the approvals.
pub(super) struct Search<'a> {
    pub model: &'a Model,
    pub program: &'a Program,
    cache: Vec<Option<Result<Receipt, Diagnostic>>>,
}

impl<'a> Search<'a> {
    pub fn new(model: &'a Model, program: &'a Program) -> Self {
        Self {
            model,
            program,
            cache: std::iter::repeat_with(|| None)
                .take(1 << model.domains.len())
                .collect(),
        }
    }

    pub fn revocation(&self) -> Finding {
        let votes = (1 << self.model.domains.len()) - 1;
        let mut f = Finding::new(
            "revocation",
            Violated,
            "stale grant was not rejected at admission",
        );
        f.explored = 1;
        f.bound = 1;
        f.trace = json!(["issue", "revoke_all", "submit_all_votes"]);
        if matches!(self.model.attempt(self.program,votes,true), Err(d) if d.code=="R_REVOKED") {
            f.status = Checked;
            f.reason = "all approvals cannot restore a revoked grant";
        }
        f
    }

    pub fn explore(&mut self, scenario: &Scenario, integrity: bool) -> Finding {
        let m = self.model;
        let mut f = Finding::new(
            if integrity {
                "integrity"
            } else {
                "availability"
            },
            Unknown,
            "unspecified domain decision",
        );
        f.scenario = Some(scenario.name.clone());
        f.bound = m.state_bound;
        let actor = if integrity {
            State::AdversaryControlled
        } else {
            State::Trusted
        };
        let mut enabled = 0u16;
        for (i, domain) in m.domains.iter().enumerate() {
            let state = scenario.state(&domain.id);
            if state == State::Unspecified {
                return f;
            }
            if state == actor {
                enabled |= 1 << i;
            }
        }
        // FIFO and declaration order choose a deterministic shortest witness.
        // Toggling a vote off creates cycles. Explore each mask only once.
        let mut seen = BTreeSet::from([0u16]);
        let mut queue = VecDeque::from([0u16]);
        let mut inconclusive = false;
        while let Some(mask) = queue.pop_front() {
            if f.explored >= f.bound {
                f.reason = "state bound exhausted before fixed point";
                f.trace = Value::Null;
                return f;
            }
            f.explored += 1;
            let outcome = self.cache[mask as usize]
                .get_or_insert_with(|| m.attempt(self.program, mask, false));
            let success = matches!(outcome,Ok(r) if r.event.is_some());
            if matches!(outcome,Err(d) if matches!(d.code,"R_FUEL"|"R_DEPTH"|"R_ITERATIONS"|"R_CONSERVATION"|"R_MOVED"))
            {
                inconclusive = true;
            }
            if success || mask == enabled {
                let mut trace = vec![
                    json!({"action":"start","actor":if integrity{"adversary"}else{"legitimate"},"mask":0}),
                ];
                let mut current = 0;
                for (i, domain) in m.domains.iter().enumerate() {
                    if mask & (1 << i) != 0 {
                        current |= 1 << i;
                        trace.push(json!({"action":"approve","domain":domain.id,"mask":current}));
                    }
                }
                trace.push(match outcome {
                    Ok(r)=>json!({"action":"submit","outcome":"committed","receipt":r}),
                    Err(d)=>json!({"action":"submit","outcome":"rolled_back","code":d.code,"span":d.span}),
                });
                f.trace = Value::Array(trace);
            }
            if success {
                f.status = if integrity { Violated } else { Checked };
                f.reason = if integrity {
                    "unauthorized transfer committed"
                } else {
                    "authorized transfer reachable"
                };
                return f;
            }
            for i in 0..m.domains.len() {
                let bit = 1 << i;
                let next = mask ^ bit;
                if enabled & bit != 0 && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        if inconclusive {
            f.reason = "execution limit or internal invariant prevented a conclusion";
        } else if integrity {
            f.status = Checked;
            f.reason = "fixed point without unauthorized transfer";
        } else {
            f.status = Violated;
            f.reason = "fixed point without authorized transfer";
        }
        f
    }
}
