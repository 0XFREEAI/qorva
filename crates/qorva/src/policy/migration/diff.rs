use super::{digest, Review, Status};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Artifact {
    pub version: u64,
    pub source_sha256: String,
    pub policy_sha256: String,
    pub program_sha256: String,
    pub report_sha256: String,
}
impl Artifact {
    pub(super) fn of(review: &Review<'_>) -> Self {
        let hash = |name: &str| {
            review.abi()[name]
                .as_str()
                .expect("internal ABI digest")
                .to_owned()
        };
        Self {
            version: review.model.vault.version,
            source_sha256: hash("source_sha256"),
            policy_sha256: hash("policy_sha256"),
            program_sha256: hash("program_sha256"),
            report_sha256: digest(review.report().as_bytes()),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Difference {
    pub source: Artifact,
    pub target: Artifact,
    pub status: Status,
    pub blockers: Vec<&'static str>,
    pub changed: Vec<&'static str>,
    pub function_changes: Vec<Value>,
    pub masks_checked: usize,
    pub expanded: Vec<Value>,
    pub narrowed: Vec<Value>,
    pub evidence_invalidated: bool,
}

/// Compare the exact interpreter artifacts. Rights are compared even for
/// combinations the example scenarios never exercise.
pub fn compare(from: &Review<'_>, to: &Review<'_>) -> Difference {
    let source = Artifact::of(from);
    let target = Artifact::of(to);
    let mut d = Difference {
        evidence_invalidated: source != target,
        source,
        target,
        status: Status::Checked,
        blockers: vec![],
        changed: vec![],
        function_changes: vec![],
        masks_checked: 0,
        expanded: vec![],
        narrowed: vec![],
    };
    let (a, b) = (&from.model, &to.model);
    let (old, new) = (a.vault, b.vault);
    if old.version.checked_add(1) != Some(new.version) {
        d.blockers.push("E_VERSION");
    }
    if !from.passed() || !to.passed() {
        d.blockers.push("E_REVIEW");
    }
    for (field, mismatch) in [
        ("principal", old.principal != new.principal),
        (
            "accounts",
            old.source != new.source || old.destination != new.destination,
        ),
        ("asset", old.asset != new.asset),
        ("revocation_domain", old.domain != new.domain),
        (
            "genesis",
            a.initial.source != b.initial.source || a.initial.destination != b.initial.destination,
        ),
        ("initial_slot", a.initial.slot != b.initial.slot),
        ("policy_name", a.name != b.name),
        ("credential_domains", json!(a.domains) != json!(b.domains)),
        (
            "scenarios",
            json!(a.scenarios) != json!(b.scenarios) || a.state_bound != b.state_bound,
        ),
        ("state_layout", a.target != b.target),
        (
            "dependencies",
            from.abi()["lockfile_sha256"] != to.abi()["lockfile_sha256"],
        ),
        (
            "profile",
            from.abi()["profile_sha256"] != to.abi()["profile_sha256"],
        ),
    ] {
        if mismatch {
            d.changed.push(field);
            if !d.blockers.contains(&"E_IDENTITY") {
                d.blockers.push("E_IDENTITY");
            }
        }
    }
    if old.budget != new.budget {
        d.changed.push("budget");
        d.blockers.push("E_BUDGET");
        let delta = json!({"field":"budget","from":old.budget,"to":new.budget});
        if new.budget > old.budget {
            d.expanded.push(delta);
        } else {
            d.narrowed.push(delta);
        }
    }
    if json!(a.rules) != json!(b.rules) {
        d.changed.push("guard_rules");
    }
    if d.source.source_sha256 != d.target.source_sha256 {
        d.changed.push("source");
    }
    // Names are diagnostic labels only. No rename or persistent identity
    // is inferred across separately compiled programs.
    if from.abi()["functions"] != to.abi()["functions"] {
        d.changed.push("function_interfaces");
        let functions = |r: &Review<'_>| -> std::collections::BTreeMap<String, Value> {
            r.abi()["functions"]
                .as_array()
                .expect("internal functions")
                .iter()
                .map(|f| {
                    (
                        f["name"].as_str().expect("function name").to_owned(),
                        f.clone(),
                    )
                })
                .collect()
        };
        let left = functions(from);
        let right = functions(to);
        for name in left
            .keys()
            .chain(right.keys())
            .collect::<std::collections::BTreeSet<_>>()
        {
            if left.get(name) != right.get(name) {
                d.function_changes
                    .push(json!({"name":name,"before":left.get(name),"after":right.get(name)}));
            }
        }
    }
    if d.source.program_sha256 != d.target.program_sha256 {
        d.changed.push("executable_definitions");
        d.blockers.push("E_PROGRAM");
    }
    for (field, ordering) in [
        (
            "grant_limit",
            a.initial.grant_limit.cmp(&b.initial.grant_limit),
        ),
        (
            "grant_expiry",
            a.initial.expires_at.cmp(&b.initial.expires_at),
        ),
    ] {
        if !ordering.is_eq() {
            d.changed.push(field);
            if ordering.is_lt() {
                d.expanded.push(json!({"field":field}));
            } else {
                d.narrowed.push(json!({"field":field}));
            }
        }
    }
    if d.blockers.contains(&"E_PROGRAM")
        || d.blockers.contains(&"E_IDENTITY")
        || from.findings()[0].status != Status::Checked
        || to.findings()[0].status != Status::Checked
    {
        d.status = Status::Unknown;
        return d;
    }
    for mask in 0..(1u16 << a.domains.len()) {
        let left = a.permissions(from.program, mask);
        let right = b.permissions(to.program, mask);
        d.masks_checked += 1;
        for (index, (before, after)) in left.iter().zip(&right).enumerate() {
            if before == after {
                continue;
            }
            let domains: Vec<_> = a
                .domains
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, domain)| &domain.id)
                .collect();
            let witness = json!({"function_id":index,"mask":mask,"votes":domains});
            if *after {
                d.expanded.push(witness);
            } else {
                d.narrowed.push(witness);
            }
        }
    }
    if !d.expanded.is_empty() {
        d.blockers.push("E_EXPANSION");
    }
    if !d.blockers.is_empty() {
        d.status = if d.blockers.as_slice() == ["E_REVIEW"]
            && from
                .findings()
                .iter()
                .chain(to.findings())
                .any(|f| matches!(f.status, Status::Unknown | Status::Unsupported))
        {
            Status::Unknown
        } else {
            Status::Violated
        };
    }
    d
}
