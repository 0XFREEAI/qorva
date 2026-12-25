use super::*;
use crate::compile;

const BRANCH: &str = "module t fn main()->Int {let x=2 if true {x+1}else{7}}";
const VAULT: &str = include_str!("../../../../examples/vault.qorva");
const GUARDED: &str = include_str!("../../../../examples/guarded.qorva");

fn invalid(source: &str, code: &str, mutate: impl FnOnce(&mut Module)) {
    let p = compile(source).unwrap();
    let mut m = lower(&p).unwrap();
    mutate(&mut m);
    assert_eq!(validate::check(&m, &p).unwrap_err().code, code);
    assert_eq!(validate(&p, &m.encode()).unwrap_err().code, code);
}

#[test]
fn malformed_headers_source_maps_and_unbound_rewrites() {
    invalid(BRANCH, "Q_HEADER", |m| m.schema = 2);
    invalid(BRANCH, "Q_HEADER", |m| m.entry = 999);
    invalid(BRANCH, "Q_SPAN", |m| {
        m.functions[0].blocks[0].span.end = BRANCH.len() + 1
    });
    invalid(BRANCH, "Q_FLOW", |m| {
        m.functions[0].blocks[0].code[0].op = Code::Leave
    });
    invalid(BRANCH, "Q_SIGNATURE", |m| m.functions[0].result = Type::Cap);
    invalid(BRANCH, "Q_SPAN", |m| {
        m.functions[0].blocks[0].code[0].span.end = usize::MAX
    });
    let p = compile(BRANCH).unwrap();
    let mut m = lower(&p).unwrap();
    let bytes = m.encode();
    assert_eq!(m, validate(&p, &bytes).unwrap());
    assert_eq!(
        validate(&p, &bytes[..bytes.len() - 1]).unwrap_err().code,
        "Q_FORMAT"
    );
    assert_eq!(
        validate(&p, &vec![0; MAX_BYTES + 1]).unwrap_err().code,
        "Q_LIMIT"
    );
    let constant = m.functions[0].blocks[0]
        .code
        .iter_mut()
        .find(|i| i.op == Code::Int(2))
        .unwrap();
    constant.op = Code::Int(99);
    validate::check(&m, &p).unwrap();
    assert_eq!(validate(&p, &m.encode()).unwrap_err().code, "Q_BINDING");
}

#[test]
fn rejects_cycles_invalid_branch_targets_orphans_and_false_terminators() {
    for replacement in [0, 1, 999] {
        invalid(BRANCH, "Q_FLOW", |m| {
            for i in &mut m.functions[0].blocks[0].code {
                if let Code::If(_, _, ref mut c) = i.op {
                    *c = replacement;
                }
            }
        });
    }
    invalid(BRANCH, "Q_FLOW", |m| {
        let f = &mut m.functions[0];
        f.blocks.push(f.blocks[1].clone());
    });
    invalid(BRANCH, "Q_FLOW", |m| {
        m.functions[0].blocks[0].exit = Exit::Diverge
    });
    invalid(
        "module t fn main()->Int{other()} fn other()->Int{42}",
        "Q_FLOW",
        |m| {
            for i in &mut m.functions[0].blocks[0].code {
                if let Code::Call(ref mut f, _) = i.op {
                    *f = 0;
                }
            }
        },
    );
}

#[test]
fn rejects_invalid_types_duplicate_registers_and_sibling_use() {
    invalid(BRANCH, "Q_TYPE", |m| {
        let ins = m.functions[0].blocks[0]
            .code
            .iter_mut()
            .find(|i| i.op == Code::Bool(true))
            .unwrap();
        ins.ty = Type::Int;
    });
    invalid(BRANCH, "Q_DEF", |m| {
        let ins = m.functions[0].blocks[0]
            .code
            .iter_mut()
            .find(|i| i.op == Code::Bool(true))
            .unwrap();
        ins.out = Some(0);
    });
    invalid(BRANCH, "Q_USE", |m| {
        let f = &mut m.functions[0];
        let sibling = f.blocks[1].code.iter().find_map(|i| i.out).unwrap();
        f.blocks[2].exit = Exit::Yield(Some(sibling));
    });
    invalid(BRANCH, "Q_USE", |m| {
        let ins = &mut m.functions[0].blocks[0].code;
        let i = ins.iter_mut().find(|i| i.op == Code::Int(2)).unwrap();
        i.op = Code::Read(i.out.unwrap());
    });
    invalid(BRANCH, "Q_JOIN", |m| {
        m.functions[0].blocks[2].exit = Exit::Yield(None)
    });
}

#[test]
fn rejects_policy_effect_and_ownership_mutations() {
    invalid(GUARDED, "Q_GUARD", |m| m.functions[0].guard = None);
    invalid(GUARDED, "Q_GUARD", |m| {
        m.functions[0].guard.as_mut().unwrap().rule = "other".into()
    });
    invalid(VAULT, "Q_EFFECT", |m| {
        m.functions[0].effects = Effects::default()
    });
    invalid(VAULT, "Q_EFFECT", |m| {
        m.functions[1].effects = Effects::default()
    });
    invalid(VAULT, "Q_USE", |m| {
        let ops = &mut m.functions[0].blocks[0].code;
        let i = ops
            .iter_mut()
            .find(|x| matches!(x.op, Code::Deposit(_)))
            .unwrap();
        // A forged reuse of a previously consumed capability.
        i.op = Code::Read(0);
    });
    invalid(VAULT, "Q_MOVE", |m| {
        let ops = &mut m.functions[0].blocks[0].code;
        let i = ops
            .iter_mut()
            .find(|x| matches!(x.op, Code::Deposit(_)))
            .unwrap();
        let Code::Deposit([asset, _]) = i.op else {
            unreachable!()
        };
        i.op = Code::Discard(asset);
        i.ty = Type::Unit;
        i.out = None;
    });
    invalid(VAULT, "Q_TYPE", |m| {
        let ops = &mut m.functions[0].blocks[0].code;
        let i = ops
            .iter_mut()
            .find(|x| matches!(x.op, Code::Withdraw(_)))
            .unwrap();
        let Code::Withdraw([_, s, a, v]) = i.op else {
            unreachable!()
        };
        i.op = Code::Withdraw([s, s, a, v]);
    });
}
