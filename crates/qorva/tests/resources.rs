use qorva::{compile, run, Limits, Value};
const EXAMPLE: &str = include_str!("../../../examples/vault.qorva");

fn entry(body: &str) -> String {
    format!("module t fn main(c:Cap)->Result effects(read,write,move,spend) {{ {body} }}")
}
fn reject(s: &str, code: &str) {
    assert_eq!(compile(s).unwrap_err().code, code, "{s}");
}
#[test]
fn unforgeable_and_noncopyable() {
    reject(
        include_str!("../../../conformance/double_move.qorva"),
        "E_MOVE",
    );
    for (body, code) in [
        ("let x:Asset=1 ok(1)", "E_TYPE"),
        ("let x:Cap=true ok(1)", "E_TYPE"),
        ("let x=Cap(1) ok(1)", "E_PARSE"),
        ("let x=Asset(10) ok(1)", "E_PARSE"),
        ("ok(deposit(42,2))", "E_TYPE"),
        ("let a=withdraw(42,1,7,2) ok(deposit(a,2))", "E_TYPE"),
        ("let x=c let y=c ok(1)", "E_MOVE"),
        ("let mut x=c ok(0)", "E_MOVE"),
        ("let mut a=withdraw(c,1,7,1) ok(deposit(a,2))", "E_MOVE"),
        ("let a=withdraw(c,1,7,1) let b=a ok(deposit(a,2))", "E_MOVE"),
        ("let x=ok(1) let y=x x", "E_MOVE"),
        ("let a=withdraw(c,1,7,1) ok(1)", "E_DROP"),
        ("withdraw(c,1,7,1); ok(1)", "E_DROP"),
        ("let x=err(1) ok(0)", "E_DROP"),
        ("err(1); ok(0)", "E_DROP"),
        ("if true {let a=withdraw(c,1,7,1)} ok(1)", "E_DROP"),
        ("if ok(1)==ok(2){ok(1)}else{ok(2)}", "E_TYPE"),
        ("ok(mint(c,25))", "E_NAME"),
        ("ok(delegate(c,25))", "E_NAME"),
        ("ok(withdraw(c))", "E_ARITY"),
    ] {
        reject(&entry(body), code);
    }
    reject(
        "module t fn withdraw()->Int {1} fn main()->Int{withdraw()}",
        "E_DUPLICATE",
    );
    reject(
        "module t fn main(c:Cap)->Asset effects(read,write,move,spend){withdraw(c,1,7,1)}",
        "E_MAIN",
    );
}

#[test]
fn assignments_shadowing_and_forbidden_argument_copies() {
    reject("module t fn f(a:Asset,b:Asset)->Int effects(read,write,move){deposit(a,2)+deposit(b,2)} fn main(c:Cap)->Result effects(read,write,move,spend){let a=withdraw(c,1,7,5) ok(f(a,a))}","E_MOVE");
    reject(
        "module t fn ignore(a:Asset)->Int { 0 } fn main()->Int{0}",
        "E_DROP",
    );
    reject(&entry("let x=c x=c ok(0)"), "E_IMMUTABLE");
    reject(
        &entry("let a=withdraw(c,1,7,1) if true {let a=7 return ok(a)} ok(deposit(a,2))"),
        "E_DROP",
    );
    compile(&entry(
        "let a=withdraw(c,1,7,1) if true {let a=7 a;} ok(deposit(a,2))",
    ))
    .unwrap();
}

#[test]
fn control_flow_must_preserve_resources() {
    for body in [
        "if true {let x=c} ok(0)",
        "repeat 1 {let x=c} ok(1)",
        "repeat 0 {let a=withdraw(c,1,7,1) deposit(a,2);} ok(0)",
        "let a=withdraw(c,1,7,1) if true {deposit(a,2);} ok(0)",
        "let a=withdraw(c,1,7,1) repeat 1 {deposit(a,2);} ok(0)",
        "let a=withdraw(c,1,7,1) true || deposit(a,2)==1; ok(0)",
        "false && deposit(withdraw(c,1,7,1),2)==1; ok(0)",
        "match err(1){ok(x){let y=c}err(e){}} ok(0)",
    ] {
        reject(&entry(body), "E_JOIN");
    }
    reject(&entry("repeat 1 {withdraw(c,1,7,1)} ok(0)"), "E_DROP");
    reject(
        &entry("let a=withdraw(c,1,7,1) if false {return err(4)} ok(deposit(a,2))"),
        "E_DROP",
    );
    reject(
        &entry("let a=withdraw(c,1,7,1) ok(deposit(a, if true {return ok(0)} else {2}))"),
        "E_DROP",
    );
    reject(
        &entry("ok(deposit(withdraw(c,1,7,1), if false {return err(0)} else {2}))"),
        "E_DROP",
    );
}

#[test]
fn effects_checked_directly_and_transitively_even_in_dead_code() {
    reject(
        &EXAMPLE.replace("effects(read, write, move, spend)", "effects()"),
        "E_EFFECT",
    );
    reject(
        &EXAMPLE.replace(
            "fn main(permission: Cap) -> Result effects(read, write, move, spend)",
            "fn main(permission: Cap) -> Result effects(read,write,move)",
        ),
        "E_EFFECT",
    );
    reject(
        "module t fn main()->Int{0} fn f(a:Asset)->Int{deposit(a,2)}",
        "E_EFFECT",
    );
    reject("module t fn main()->Int effects(network){0}", "E_EFFECT");
    reject(
        "module t fn main()->Int effects(write,write){0}",
        "E_EFFECT",
    );
    reject("module t fn main(c:Cap)->Result {if false {return ok(deposit(withdraw(c,1,7,1),2))} ok(0)}","E_EFFECT");
    compile("module t fn main()->Int {pure()} fn pure()->Int effects(write){0}").unwrap();
}

#[test]
fn exhaustive_result_match_and_scalar_profile() {
    for (tag, expected) in [("ok", 42), ("err", 40)] {
        let text =
            format!("module t fn main()->Int {{match {tag}(41) {{ok(x) {{x+1}} err(e) {{e-1}}}}}}");
        assert_eq!(
            run(&compile(&text).unwrap(), Limits::default()).unwrap(),
            Value::Int(expected)
        );
    }
    reject(&entry("match ok(4){ok(x){ok(x)}}"), "E_PARSE");
    reject(&entry("match 4{ok(x){ok(x)} err(e){err(e)}}"), "E_TYPE");
    reject(&entry("match ok(1){ok(x){x} err(e){err(e)}}"), "E_TYPE");
    reject(
        &entry("match ok(1){ok(x){let x=1 ok(x)} err(e){err(e)}}"),
        "E_DUPLICATE",
    );
    let p = compile(EXAMPLE).unwrap();
    assert_eq!(run(&p, Limits::default()).unwrap_err().code, "R_PROFILE");
}
