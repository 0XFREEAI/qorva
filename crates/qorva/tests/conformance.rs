use qorva::{
    compile, run, Limits, Value, MAX_FUNCTIONS, MAX_LOCALS, MAX_NESTING, MAX_SOURCE_BYTES,
    MAX_TOKENS,
};

fn value(body: &str) -> Value {
    execute(&format!("module test fn main() -> Int {{ {body} }}"))
}
fn execute(s: &str) -> Value {
    run(&compile(s).unwrap(), Limits::default()).unwrap()
}
fn rejected(source: &str, code: &str) {
    assert_eq!(compile(source).unwrap_err().code, code, "{source}");
}
fn trap(body: &str, code: &str) {
    let p = compile(&format!("module test fn main() -> Int {{ {body} }}")).unwrap();
    assert_eq!(run(&p, Limits::default()).unwrap_err().code, code);
}

#[test]
fn real_examples() {
    assert_eq!(
        execute(include_str!("../../../examples/hello.qorva")),
        Value::Int(42)
    );
    assert_eq!(
        execute(include_str!("../../../examples/bounded.qorva")),
        Value::Int(42)
    );
    assert_eq!(
        execute(include_str!("../../../examples/boolean.qorva")),
        Value::Bool(true)
    );
}
#[test]
fn precedence_and_associativity() {
    for (expr, n) in [
        ("2+3*4", 14),
        ("(2+3)*4", 20),
        ("10-3-2", 5),
        ("24/3/2", 4),
        ("-7%3", -1),
        ("-7/3", -2),
    ] {
        assert_eq!(value(&format!("return {expr}")), Value::Int(n));
    }
    assert_eq!(
        execute("module t fn main()->Bool { return false || true && 1+2*3 == 7 }"),
        Value::Bool(true)
    );
}
#[test]
fn booleans_comparison_and_short_circuit() {
    for expr in [
        "true || (1/0==0)",
        "!(false && (1/0==0))",
        "1 < 2 && 2 <= 2 && 3 > 2 && 3 >= 3",
        "true != false && true == true",
        "!!true",
    ] {
        assert_eq!(
            execute(&format!("module t fn main()->Bool{{return {expr}}}")),
            Value::Bool(true)
        );
    }
}
#[test]
fn checked_arithmetic_boundaries() {
    assert_eq!(value("return -9223372036854775808"), Value::Int(i64::MIN));
    assert_eq!(value("return 9223372036854775807"), Value::Int(i64::MAX));
    for body in [
        "return 9223372036854775807+1",
        "return -9223372036854775808-1",
        "return 9223372036854775807*2",
        "return -(-9223372036854775808)",
        "return -9223372036854775808 / -1",
        "return -9223372036854775808 % -1",
    ] {
        trap(body, "R_OVERFLOW");
    }
    trap("return 1/0", "R_ZERO");
    trap("return 1%0", "R_ZERO");
    rejected(
        "module t fn main()->Int{return 9223372036854775808}",
        "E_INT",
    );
}
#[test]
fn branching_and_all_return_paths() {
    assert_eq!(
        value("if false { return 9 } else { return 42 }"),
        Value::Int(42)
    );
    assert_eq!(value("if false { return 9 } return 42"), Value::Int(42));
    assert_eq!(
        value("let a = if true { 42 } else { 0 } return a"),
        Value::Int(42)
    );
    rejected("module t fn main()->Int{if true {return 1}}", "E_TYPE");
    rejected("module t fn main()->Int{if true {1}else{false}}", "E_TYPE");
    rejected("module t fn main()->Int{repeat 1{return 1}}", "E_TYPE");
}
#[test]
fn lexical_scope_and_shadowing() {
    assert_eq!(
        value("let x=42 if true {let x=3 x;} return x"),
        Value::Int(42)
    );
    assert_eq!(value("let mut x=1 if true{x=42} return x"), Value::Int(42));
    rejected(
        "module t fn main()->Int{if true{let x=1} return x}",
        "E_NAME",
    );
    rejected(
        "module t fn main()->Int{let x=1 let x=2 return x}",
        "E_DUPLICATE",
    );
    rejected(
        "module t fn f(x:Int)->Int{let x=2 return x} fn main()->Int{return 0}",
        "E_DUPLICATE",
    );
}
#[test]
fn counted_loops_evaluate_count_once_and_reset_scope() {
    assert_eq!(
        value("let mut n=6 let mut sum=0 repeat n{let x=7 sum=sum+x n=0}return sum"),
        Value::Int(42)
    );
    assert_eq!(value("repeat 0 {return 1/0} return 42"), Value::Int(42));
    assert_eq!(
        value("repeat 4 {if true{return 42}} return 0"),
        Value::Int(42)
    );
    trap("repeat -1 {} return 0", "R_ITERATIONS");
    trap("repeat 10001 {} return 0", "R_ITERATIONS");
}
#[test]
fn function_calls_forward_definitions_and_isolation() {
    assert_eq!(execute("module t fn main()->Int {return choose(true,20,22)} fn choose(b:Bool,a:Int,c:Int)->Int {if b{a+c}else{0}}"),Value::Int(42));
    rejected(
        "module t fn f()->Int{return x} fn main()->Int{let x=1 return f()}",
        "E_NAME",
    );
    rejected("module t fn main()->Int{return missing()}", "E_NAME");
    rejected(
        "module t fn f(x:Int)->Int{return x} fn main()->Int{return f()}",
        "E_ARITY",
    );
    rejected(
        "module t fn f(x:Int)->Int{return x} fn main()->Int{return f(true)}",
        "E_TYPE",
    );
}
#[test]
fn reject_recursion_even_in_dead_branches() {
    rejected(
        "module t fn main()->Int{if false{return main()} return 0}",
        "E_RECURSION",
    );
    rejected(
        include_str!("../../../conformance/recursive.qorva"),
        "E_RECURSION",
    );
}
#[test]
fn types_mutability_and_unknown_names() {
    for s in [
        "let x:Int=true return 0",
        "return true+1",
        "return !1",
        "return 1&&true",
        "return false==1",
        "if 1{return 0} return 1",
        "repeat true{} return 0",
        "let mut x=1 x=true return 0",
        "return 1+(if true{}else{})",
    ] {
        rejected(&format!("module t fn main()->Int{{{s}}}"), "E_TYPE");
    }
    rejected(
        include_str!("../../../conformance/immutable.qorva"),
        "E_IMMUTABLE",
    );
    rejected("module t fn main()->Int{return x}", "E_NAME");
}
#[test]
fn reject_invalid_structure() {
    rejected("module t", "E_MAIN");
    rejected("module t fn main(a:Int)->Int{return a}", "E_MAIN");
    rejected(
        "module t fn main()->Int{return 1} fn main()->Int{return 2}",
        "E_DUPLICATE",
    );
    rejected(
        "module t fn f(x:Int,x:Int)->Int{return x} fn main()->Int{return 0}",
        "E_DUPLICATE",
    );
    rejected("module t fn main()->Int {return 1", "E_PARSE");
    rejected("module t fn main()->Int{return @}", "E_LEX");
    rejected("module t fn main()->String{return 1}", "E_TYPE");
    rejected("module t fn let()->Int{return 1}", "E_PARSE");
}
#[test]
fn stable_spans_comments_and_unicode_diagnostics() {
    let s = "module t // 🎉\nfn main()->Int { return € }";
    let d = compile(s).unwrap_err();
    assert_eq!(&s[d.span.start..d.span.end], "€");
    assert_eq!(d.location(s), (2, 25));
    assert_eq!(value("// note\n return 42;"), Value::Int(42));
}
#[test]
fn size_and_nesting_limits() {
    rejected(&" ".repeat(MAX_SOURCE_BYTES + 1), "E_LIMIT");
    rejected(&"+ ".repeat(MAX_TOKENS + 1), "E_LIMIT");
    rejected(
        &format!(
            "module t fn main()->Int{{return {}1{}}}",
            "(".repeat(MAX_NESTING + 1),
            ")".repeat(MAX_NESTING + 1)
        ),
        "E_LIMIT",
    );
    rejected(
        &format!(
            "module t fn main()->Int{{return {}}}",
            vec!["1"; 300].join("+")
        ),
        "E_LIMIT",
    );
    let functions = (0..MAX_FUNCTIONS + 1)
        .map(|i| format!("fn f{i}()->Int{{return 0}} "))
        .collect::<String>();
    rejected(&format!("module t {functions}"), "E_LIMIT");
    let locals = (0..MAX_LOCALS + 1)
        .map(|i| format!("let x{i}=0 "))
        .collect::<String>();
    rejected(
        &format!("module t fn main()->Int{{{locals} return 0}}"),
        "E_LIMIT",
    );
}
#[test]
fn runtime_limits_and_independent_runs() {
    let p = compile("module t fn main()->Int{let mut x=0 repeat 10000{x=x+1} return x}").unwrap();
    assert_eq!(
        run(
            &p,
            Limits {
                steps: 10,
                ..Limits::default()
            }
        )
        .unwrap_err()
        .code,
        "R_FUEL"
    );
    assert_eq!(
        run(
            &p,
            Limits {
                iterations: 1,
                ..Limits::default()
            }
        )
        .unwrap_err()
        .code,
        "R_ITERATIONS"
    );
    assert_eq!(
        run(
            &p,
            Limits {
                call_depth: 0,
                ..Limits::default()
            }
        )
        .unwrap_err()
        .code,
        "R_DEPTH"
    );
    for _ in 0..2 {
        assert_eq!(run(&p, Limits::default()).unwrap(), Value::Int(10000));
    }
}
#[test]
fn execution_order_is_left_to_right() {
    trap("return (1/0)+(9223372036854775807+1)", "R_ZERO");
    trap("return (9223372036854775807+1)+(1/0)", "R_OVERFLOW");
    let p=compile("module t fn f(a:Int,b:Int)->Int{return a+b} fn main()->Int{return f(1/0,9223372036854775807+1)}").unwrap();
    assert_eq!(run(&p, Limits::default()).unwrap_err().code, "R_ZERO");
}
#[test]
fn returned_values_propagate_through_expression_contexts() {
    assert_eq!(
        value("return 1+(if true{return 42}else{0})"),
        Value::Int(42)
    );
    assert_eq!(
        value("let x:Int=if true{return 42}else{0} return x"),
        Value::Int(42)
    );
    assert_eq!(execute("module t fn f(x:Int)->Int{return x} fn main()->Int{return f(if true{return 42}else{0})}"),Value::Int(42));
}
#[test]
fn arithmetic_reference_corpus() {
    for a in -20..20_i64 {
        for b in -20..20_i64 {
            assert_eq!(
                value(&format!("return ({a})*({b})+({a})-({b})")),
                Value::Int(a * b + a - b)
            );
        }
    }
}
#[test]
fn malformed_input_smoke_corpus_never_panics() {
    let mut seed = 71_u64;
    let alphabet = b"abcdef012345{}()+-*/:;!= \n";
    for _ in 0..2000 {
        let mut source = String::from("module t fn main()->Int{");
        for _ in 0..64 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            source.push(alphabet[(seed >> 32) as usize % alphabet.len()] as char);
        }
        source.push('}');
        if let Ok(p) = compile(&source) {
            let _ = run(
                &p,
                Limits {
                    steps: 200,
                    ..Limits::default()
                },
            );
        }
    }
}

#[test]
fn combined_evaluation_depth_is_bounded_across_nonrecursive_calls() {
    let mut text = String::from("module stress ");
    for i in 0..64 {
        let name = if i == 0 {
            "main".to_owned()
        } else {
            format!("f{i}")
        };
        let inner = if i == 63 {
            "0".to_owned()
        } else {
            format!("f{}()", i + 1)
        };
        text.push_str(&format!(
            "fn {name}()->Int{{return {}{inner}{}}}",
            "1+(".repeat(12),
            ")".repeat(12)
        ));
    }
    let p = compile(&text).unwrap();
    let error = run(&p, Limits::default()).unwrap_err();
    assert_eq!(error.code, "R_DEPTH");
    assert!(error.message.contains("combined"));
}

#[test]
fn diagnostic_location_handles_public_offsets_inside_utf8() {
    let d = qorva::Diagnostic {
        code: "E_TEST",
        message: "test".into(),
        span: qorva::Span { start: 2, end: 3 },
    };
    assert_eq!(d.location("aΩ"), (1, 2));
}
