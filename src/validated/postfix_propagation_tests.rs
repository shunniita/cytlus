use super::*;
use crate::types::{BodyId, BodyOwner, IntWidth};

fn ownership_diagnostics(source: &str) -> Vec<String> {
    let mut modules = crate::modules::InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    let (mut loaded, standard) =
        crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    match analyze_program(&loaded.program, checked, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

fn check_ownership(body: &str, expected: &[&str]) {
    let source = format!(
        "import std; #[move] struct H {{}} struct BoxR {{ item:std.Result<H,u8> }}
        fn drop_h(h:H) {{}} fn read_h(h:&H) -> i32 {{ return 0; }}
        fn pair(h:&H,n:i32) {{}} {body}"
    );
    assert_eq!(ownership_diagnostics(&source), expected, "{body}");
}

#[test]
fn propagation_consumes_the_same_whole_operand_as_owned_match() {
    for extraction in [
        "let h=r?;",
        "match(r) { std.Result::Ok(h)=>{}, std.Result::Err(e)=>{return std.Result::<i32,u8>::Err(e);} }",
    ] {
        check_ownership(
            &format!(
                "fn f(r:std.Result<H,u8>) -> std.Result<i32,u8> {{ {extraction} r; return std.Result::<i32,u8>::Ok(0); }}"
            ),
            &["use of moved value"],
        );
    }
    for expression in [
        "b.item?",
        "match(b.item) { std.Result::Ok(h)=>0, std.Result::Err(e)=>0 }",
    ] {
        check_ownership(
            &format!(
                "fn f(b:BoxR) -> std.Result<i32,u8> {{ {expression}; return std.Result::<i32,u8>::Ok(0); }}"
            ),
            &["cannot move a field out of a struct"],
        );
    }
    check_ownership(
        "fn f(r:std.Result<H,u8>) -> std.Result<i32,u8> { let previous=r; let h=r?; return std.Result::<i32,u8>::Ok(0); }",
        &["use of moved value"],
    );
}

#[test]
fn propagation_unwinds_failure_only_and_keeps_success_state() {
    for extraction in [
        "r?;",
        "match(r) { std.Result::Ok(_)=>{}, std.Result::Err(e)=>{return std.Result::<H,u8>::Err(e);} }",
    ] {
        check_ownership(
            &format!(
                "fn f(h:H,r:std.Result<i32,u8>) -> std.Result<H,u8> {{ errdefer drop_h(h); {extraction} return std.Result::<H,u8>::Ok(h); }}"
            ),
            &[],
        );
        check_ownership(
            &format!(
                "fn f(h:H,r:std.Result<i32,u8>) -> std.Result<H,u8> {{ errdefer drop_h(h); errdefer drop_h(h); {extraction} return std.Result::<H,u8>::Ok(h); }}"
            ),
            &["cannot move a value protected by errdefer"],
        );
    }
    check_ownership(
        "fn f(h:H) -> std.Result<H,u8> { errdefer drop_h(h); return std.Result::<H,u8>::Ok(std.Result::<H,u8>::Ok(h)?); }",
        &["cannot move a value protected by errdefer"],
    );
    check_ownership(
        "fn f(r:std.Result<H,u8>) -> std.Result<i32,u8> { defer { r; } let h=r?; return std.Result::<i32,u8>::Ok(0); }",
        &["cannot move a value protected by defer"],
    );
}

#[test]
fn propagation_preserves_complete_expression_move_and_borrow_conflicts() {
    check_ownership(
        "fn f(h:H) -> std.Result<i32,u8> { pair(&h, std.Result::<i32,u8>::Ok(read_h(&h))?); return std.Result::<i32,u8>::Ok(0); }",
        &[],
    );
    check_ownership(
        "fn consume(h:H)->std.Result<i32,u8> {return std.Result::<i32,u8>::Ok(0);} fn f(h:H)->std.Result<i32,u8> { pair(&h,consume(h)?); return std.Result::<i32,u8>::Ok(0); }",
        &["reference argument overlaps a move in another argument of the same call"],
    );
    check_ownership(
        "fn f(initial:H,r:std.Result<i32,u8>)->std.Result<i32,u8> { let mut h=initial; h=std.Result::<H,u8>::Ok(h)?; drop_h(h); return std.Result::<i32,u8>::Ok(r?); }",
        &[],
    );
    check_ownership(
        "fn join(a:i32,b:i32){} fn bump(n:&mut i32)->std.Result<i32,u8>{n=n+1;return std.Result::<i32,u8>::Ok(n);} fn f()->std.Result<i32,u8>{let mut n=0; join(bump(&mut n)?,n); return std.Result::<i32,u8>::Ok(0);}",
        &["place overlaps a mutable reference call in the same full expression"],
    );
}

#[test]
fn propagation_is_a_value_and_does_not_guarantee_exit() {
    for assignment in ["r?=1", "r?+=1"] {
        check_ownership(
            &format!(
                "fn f(r:std.Result<i32,u8>)->std.Result<i32,u8>{{{assignment}; return std.Result::<i32,u8>::Ok(0);}}"
            ),
            &["invalid left-hand side of assignment"],
        );
    }
    for (argument, parameter) in [("&r?", "&i32"), ("&mut r?", "&mut i32")] {
        check_ownership(
            &format!(
                "fn read(n:{parameter}){{}} fn f(r:std.Result<i32,u8>)->std.Result<i32,u8>{{read({argument}); return std.Result::<i32,u8>::Ok(0);}}"
            ),
            &["reference argument requires a place"],
        );
    }
    check_ownership(
        "fn f(r:std.Result<i32,u8>)->std.Result<i32,u8>{r?;}",
        &["`f` does not return a value on every path"],
    );
    check_ownership(
        "fn f(o:std.Option<i32>,r:std.Result<i32,u8>)->std.Result<i32,u8>{let std.Option::Some(n)=o else {r?;}; return std.Result::<i32,u8>::Ok(n);}",
        &["the `else` block of `let`-`else` must end with `return`, `break`, or `continue`"],
    );
}

#[test]
fn propagation_checks_generic_literal_and_projected_success_moves() {
    for definition in [
        "fn unused<T,E>(r:std.Result<T,E>)->std.Result<i32,E> {let h=r?; r; return std.Result::<i32,E>::Ok(0);}",
        "fn outer() {let f=fn(r:std.Result<i32,u8>)->std.Result<i32,u8> {let h=H{}; let n=r?; drop_h(h); drop_h(h); return std.Result::<i32,u8>::Ok(n);};}",
    ] {
        check_ownership(definition, &["use of moved value"]);
    }
    check_ownership(
        "fn pass<T,E>(r:std.Result<T,E>)->std.Result<T,E> {return std.Result::<T,E>::Ok(r?);} fn f(r:std.Result<H,u8>)->std.Result<i32,u8> {let h=pass::<H,u8>(r)?; drop_h(h); drop_h(h); return std.Result::<i32,u8>::Ok(0);}",
        &["use of moved value"],
    );
    check_ownership(
        "struct BoxH {item:H} fn f(r:std.Result<BoxH,u8>)->std.Result<i32,u8> {let h=r?.item; drop_h(h); drop_h(h); return std.Result::<i32,u8>::Ok(0);}",
        &["cannot move a field out of a struct", "use of moved value"],
    );
    check_ownership(
        "fn f(r:std.Result<[i32;1],u8>)->std.Result<i32,u8> {let h=H{}; let n=r?[0]; drop_h(h); drop_h(h); return std.Result::<i32,u8>::Ok(n);}",
        &["use of moved value"],
    );
}

#[test]
fn propagation_preserves_match_evaluation_phases_and_guard_protection() {
    let definitions = "fn make(n:i32)->std.Result<i32,u8>{return std.Result::<i32,u8>::Ok(n);} fn bump(n:&mut i32)->std.Result<i32,u8>{n=n+1; return make(n);}";
    for operand in [
        "match(b){true=>bump(&mut n),false=>make(n)}",
        "match(b){true if bump(&mut n)? > 0=>make(n), _=>make(n)}",
    ] {
        check_ownership(
            &format!(
                "{definitions} fn f(b:bool)->std.Result<i32,u8>{{let mut n=0; let v=({operand})?; return make(v);}}"
            ),
            &[],
        );
    }
    check_ownership(
        "enum E {One(H),Two} fn consume(e:E)->std.Result<bool,u8>{return std.Result::<bool,u8>::Ok(true);} fn f(e:E)->std.Result<i32,u8> {match(&e){E::One(_) if consume(e)?=>{},_=>{}} return std.Result::<i32,u8>::Ok(0);}",
        &["`match` guard cannot change or consume the observed place"],
    );
}

#[test]
fn propagation_failure_ends_guard_observation_before_cleanup() {
    let definitions = "enum E {A,B}
        fn replace(e:&mut E)->std.Result<bool,u8>{e=E::B(); return std.Result::<bool,u8>::Ok(true);}";
    for control in [
        "match(&e){_ if true=>{},_=>{}} return std.Result::<i32,u8>::Err(0u8);",
        "match(&e){_ if r?=>{},_=>{}} return std.Result::<i32,u8>::Ok(0);",
    ] {
        check_ownership(
            &format!(
                "{definitions} fn f(r:std.Result<bool,u8>)->std.Result<i32,u8>{{let mut e=E::A(); errdefer replace(&mut e); {control}}}"
            ),
            &[],
        );
    }
    check_ownership(
        &format!(
            "{definitions} fn f()->std.Result<i32,u8>{{let mut e=E::A(); errdefer replace(&mut e); match(&e){{_ if replace(&mut e)?=>{{}},_=>{{}}}} return std.Result::<i32,u8>::Ok(0);}}"
        ),
        &["`match` guard cannot change or consume the observed place"],
    );
}

#[test]
fn propagation_facts_keep_instances_and_nested_bodies_separate() {
    let source = "import std;
        fn convert<T,E>(r:std.Result<T,E>) -> std.Result<u8,E> {
            let n = r?;
            let f = fn(x:std.Result<i32,u8>) -> std.Result<bool,u8> {
                let v = x?;
                return std.Result::<bool,u8>::Ok(v > 0);
            };
            return std.Result::<u8,E>::Ok(1u8);
        }
        fn normal(r:std.Result<i32,u8>) -> std.Result<bool,u8> {
            let v = r?;
            return std.Result::<bool,u8>::Ok(v > 0);
        }
        fn main() {
            convert::<i32,i32>(std.Result::<i32,i32>::Ok(1));
            convert::<bool,i64>(std.Result::<bool,i64>::Ok(false));
        }";
    let mut modules = crate::modules::InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    let (mut loaded, standard) =
        crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    let validated = analyze_program(&loaded.program, checked, None).unwrap();
    let i32_type = ResolvedType::Int {
        width: IntWidth::W32,
        signed: true,
    };
    let i64_type = ResolvedType::Int {
        width: IntWidth::W64,
        signed: true,
    };
    let u8_type = ResolvedType::Int {
        width: IntWidth::W8,
        signed: false,
    };
    let mut concrete = Vec::new();
    for (function, definition) in validated.defined_functions() {
        if !matches!(definition.name.value.as_str(), "convert" | "normal") {
            continue;
        }
        let body = BodyId::Function(BodyOwner::Concrete(function));
        let facts = validated.body_analysis(body).unwrap();
        assert_eq!(facts.propagations.len(), 1);
        let crate::ast::Statement::Let { value, .. } = &definition.body.statements[0] else {
            panic!("let")
        };
        let (site, expected) = &facts.propagations[0];
        assert_eq!(*site, value.span());
        let proof = validated.propagation_at(body, *site).unwrap();
        let crate::ast::Expression::Propagate { token, .. } = value else {
            panic!("propagation")
        };
        assert_eq!(proof.operator, token.span);
        assert_eq!(proof, expected);
        assert_eq!(validated.propagation_at(body, proof.operator), None);
        assert_eq!(
            validated.body_standard_result(body).map(Into::into),
            Some(proof.output)
        );
        assert_eq!(
            validated.function_signature(function).params[0].ty,
            ResolvedType::Enum(proof.input.enum_id)
        );
        assert_eq!(
            validated.enum_schema(proof.input.enum_id).variants[proof.input.success_variant.0]
                .payload[0]
                .ty,
            proof.success_type
        );
        for result in [proof.input, proof.output] {
            assert_eq!(
                validated.enum_schema(result.enum_id).variants[result.failure_variant.0].payload[0]
                    .ty,
                *proof.failure.error_type().unwrap()
            );
        }
        assert_ne!(proof.input.enum_id, proof.output.enum_id);
        if definition.name.value == "normal" {
            assert_eq!(proof.success_type, i32_type);
            assert_eq!(*proof.failure.error_type().unwrap(), u8_type);
            continue;
        }
        concrete.push((*site, proof.clone()));
        let child = facts.children[0].1;
        let child_facts = validated.body_analysis(child).unwrap();
        assert_eq!(child_facts.propagations.len(), 1);
        let child_site = child_facts.propagations[0].0;
        let crate::ast::Statement::Let {
            value: crate::ast::Expression::FunctionLiteral { body: literal, .. },
            ..
        } = &definition.body.statements[1]
        else {
            panic!("literal binding")
        };
        let crate::ast::Statement::Let { value, .. } = &literal.statements[0] else {
            panic!("literal let")
        };
        assert_eq!(child_site, value.span());
        let child_proof = validated.propagation_at(child, child_site).unwrap();
        assert_eq!(child_proof.success_type, i32_type);
        assert_eq!(*child_proof.failure.error_type().unwrap(), u8_type);
        assert_eq!(
            Some(child_proof.output),
            validated.body_standard_result(child).map(Into::into)
        );
        assert_ne!(child_proof.output.enum_id, proof.output.enum_id);
        assert_eq!(validated.propagation_at(body, child_site), None);
        assert_eq!(validated.propagation_at(child, *site), None);
    }
    assert_eq!(concrete.len(), 2);
    assert_eq!(concrete[0].0, concrete[1].0);
    assert_ne!(concrete[0].1.input.enum_id, concrete[1].1.input.enum_id);
    assert!(
        concrete
            .iter()
            .any(|(_, proof)| proof.success_type == i32_type
                && *proof.failure.error_type().unwrap() == i32_type)
    );
    assert!(
        concrete
            .iter()
            .any(|(_, proof)| proof.success_type == ResolvedType::Bool
                && *proof.failure.error_type().unwrap() == i64_type)
    );
}

#[test]
fn declaration_only_propagation_schemas_do_not_escape_into_validated_bodies() {
    for literal in [
        "",
        "let f = fn(x:std.Result<i32,u8>) -> std.Result<bool,u8> { let n = x?; return std.Result::<bool,u8>::Ok(n > 0); };",
    ] {
        for concrete in [
            "",
            "fn concrete(x:std.Result<str,i64>) -> std.Result<bool,i64> { let n = x?; return std.Result::<bool,i64>::Ok(true); }",
        ] {
            let source = format!(
                "import std; fn unused<T,E>(r:std.Result<T,E>, fallback:std.Result<bool,E>) -> std.Result<bool,E> {{ let n = r?; {literal} return fallback; }} {concrete}"
            );
            let mut modules = crate::modules::InMemoryModuleSource::new();
            modules.add_file("main.cyt", &source);
            let (mut loaded, standard) =
                crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
            let checked =
                standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
            let validated = analyze_program(&loaded.program, checked, None).unwrap();
            let declaration = FunctionId(
                loaded
                    .program
                    .functions
                    .iter()
                    .position(|function| function.name.value == "unused")
                    .unwrap(),
            );
            let mut bodies = vec![BodyId::Function(BodyOwner::Declaration(declaration))];
            while let Some(body) = bodies.pop() {
                let facts = validated.body_analysis(body).unwrap();
                assert_eq!(facts.standard_propagation, None);
                assert!(
                    facts.propagations.is_empty(),
                    "declaration-only schemas escaped: {:?}",
                    facts.propagations
                );
                for site in &facts.expressions {
                    assert_eq!(validated.propagation_at(body, *site), None);
                }
                bodies.extend(facts.children.iter().map(|(_, child)| *child));
            }
            if concrete.is_empty() && literal.is_empty() {
                assert_eq!(validated.enums().len(), 0);
            }
            if !concrete.is_empty() {
                let function = validated
                    .defined_functions()
                    .find(|(_, definition)| definition.name.value == "concrete")
                    .unwrap()
                    .0;
                let body = BodyId::Function(BodyOwner::Concrete(function));
                let facts = validated.body_analysis(body).unwrap();
                assert_eq!(facts.propagations.len(), 1);
                let proof = validated
                    .propagation_at(body, facts.propagations[0].0)
                    .unwrap();
                assert_eq!(proof.success_type, ResolvedType::Str);
                assert_eq!(
                    *proof.failure.error_type().unwrap(),
                    ResolvedType::Int {
                        width: IntWidth::W64,
                        signed: true
                    }
                );
                assert_eq!(
                    validated.enum_schema(proof.input.enum_id).variants
                        [proof.input.success_variant.0]
                        .payload[0]
                        .ty,
                    ResolvedType::Str
                );
                for result in [proof.input, proof.output] {
                    assert_eq!(
                        validated.enum_schema(result.enum_id).variants[result.failure_variant.0]
                            .payload[0]
                            .ty,
                        *proof.failure.error_type().unwrap()
                    );
                }
            }
        }
    }
}

#[test]
fn option_propagation_matches_owned_match_move_and_cleanup_rules() {
    let definitions =
        "import std; #[move] struct H{} struct BoxO{item:std.Option<H>} struct BoxH{item:H}
        fn drop_h(h:H){} fn pair(h:&H,n:i32){}";
    for (body, expected) in [
        (
            "fn f(x:std.Option<H>)->std.Option<bool>{let h=x?;x;return std.Option::<bool>::None();}",
            vec!["use of moved value"],
        ),
        (
            "fn f(x:std.Option<H>)->std.Option<bool>{let old=x;let h=x?;return std.Option::<bool>::None();}",
            vec!["use of moved value"],
        ),
        (
            "fn f(x:std.Option<H>)->std.Option<bool>{let h=x?;drop_h(h);drop_h(h);return std.Option::<bool>::None();}",
            vec!["use of moved value"],
        ),
        (
            "fn f(x:BoxO)->std.Option<bool>{x.item?;return std.Option::<bool>::None();}",
            vec!["cannot move a field out of a struct"],
        ),
        (
            "fn f(x:std.Option<BoxH>)->std.Option<bool>{let h=x?.item;return std.Option::<bool>::None();}",
            vec!["cannot move a field out of a struct"],
        ),
        (
            "fn f(x:std.Option<H>)->std.Option<bool>{defer{x;} x?;return std.Option::<bool>::None();}",
            vec!["cannot move a value protected by defer"],
        ),
        (
            "fn f(h:H,x:std.Option<i32>)->std.Option<bool>{defer drop_h(h);defer drop_h(h);x?;return std.Option::<bool>::None();}",
            vec!["cannot move a value protected by defer"],
        ),
        (
            "fn unused<T>(x:std.Option<T>)->std.Option<bool>{x?;x;return std.Option::<bool>::None();}",
            vec!["use of moved value"],
        ),
        (
            "fn outer(){let f=fn(x:std.Option<i32>)->std.Option<bool>{let h=H{};let n=x?;drop_h(h);drop_h(h);return std.Option::<bool>::None();};}",
            vec!["use of moved value"],
        ),
        (
            "fn consume(h:H)->std.Option<i32>{return std.Option::<i32>::Some(1);} fn f(h:H)->std.Option<bool>{pair(&h,consume(h)?);return std.Option::<bool>::None();}",
            vec!["reference argument overlaps a move in another argument of the same call"],
        ),
        (
            "fn f(h:H,x:std.Option<i32>)->std.Option<bool>{defer drop_h(h);x?;return std.Option::<bool>::None();}",
            vec![],
        ),
        (
            "fn f(x:std.Option<H>)->std.Option<bool>{let h=x?;defer drop_h(h);return std.Option::<bool>::None();}",
            vec![],
        ),
    ] {
        let source = format!("{definitions} {body}");
        assert_eq!(ownership_diagnostics(&source), expected, "{body}");
    }
    for extraction in [
        "let h=x?;",
        "match(x){std.Option::Some(h)=>{},std.Option::None()=>{return std.Option::<bool>::None();}}",
    ] {
        let source = format!(
            "{definitions} fn f(x:std.Option<H>)->std.Option<bool>{{{extraction} x; return std.Option::<bool>::None();}}"
        );
        assert_eq!(
            ownership_diagnostics(&source),
            ["use of moved value"],
            "{extraction}"
        );
    }
}

#[test]
fn option_propagation_facts_separate_concrete_generic_and_literal_bodies() {
    let source = "import std;
        fn relay<T>(x:std.Option<T>)->std.Option<bool> {
            let n=x?;
            let f=fn(y:std.Option<i64>)->std.Option<u8>{let n=y?;return std.Option::<u8>::None();};
            return std.Option::<bool>::None();
        }
        fn unused<T>(x:std.Option<T>)->std.Option<bool>{x?;return std.Option::<bool>::None();}
        fn main(){relay::<i32>(std.Option::<i32>::Some(1));relay::<str>(std.Option::<str>::None());}";
    let mut modules = crate::modules::InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    let (mut loaded, standard) =
        crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    let validated = analyze_program(&loaded.program, checked, None).unwrap();
    let mut instances = Vec::new();
    let mut success_types = Vec::new();
    for (id, definition) in validated.defined_functions() {
        if definition.name.value != "relay" {
            continue;
        }
        let body = BodyId::Function(BodyOwner::Concrete(id));
        let facts = validated.body_analysis(body).unwrap();
        assert_eq!(facts.propagations.len(), 1);
        let (site, proof) = &facts.propagations[0];
        assert_eq!(validated.propagation_at(body, *site), Some(proof));
        assert_eq!(validated.body_standard_result(body), None);
        assert_eq!(proof.failure, crate::types::PropagationFailure::None);
        assert_eq!(
            facts.standard_propagation.as_ref().unwrap().schema,
            proof.output
        );
        assert_eq!(
            validated.function_signature(id).return_type,
            ResolvedType::Enum(proof.output.enum_id)
        );
        for target in [proof.input, proof.output] {
            let schema = validated.enum_schema(target.enum_id);
            assert_eq!(schema.variants[target.success_variant.0].name, "Some");
            assert_eq!(schema.variants[target.failure_variant.0].name, "None");
            assert!(schema.variants[target.failure_variant.0].payload.is_empty());
        }
        assert_eq!(
            validated.enum_schema(proof.input.enum_id).variants[proof.input.success_variant.0]
                .payload[0]
                .ty,
            proof.success_type
        );
        let child = facts.children[0].1;
        let child_facts = validated.body_analysis(child).unwrap();
        assert_eq!(child_facts.propagations.len(), 1);
        let (child_site, child_proof) = &child_facts.propagations[0];
        assert_eq!(child_proof.failure, crate::types::PropagationFailure::None);
        assert_eq!(
            child_proof.success_type,
            ResolvedType::Int {
                width: IntWidth::W64,
                signed: true
            }
        );
        assert_eq!(validated.body_standard_result(child), None);
        assert_eq!(
            child_facts.standard_propagation.as_ref().unwrap().schema,
            child_proof.output
        );
        assert_ne!(child_proof.output.enum_id, proof.output.enum_id);
        assert_eq!(validated.propagation_at(body, *child_site), None);
        assert_eq!(validated.propagation_at(child, *site), None);
        instances.push((*site, proof.input.enum_id));
        success_types.push(proof.success_type.clone());
    }
    assert_eq!(instances.len(), 2);
    assert_eq!(instances[0].0, instances[1].0);
    assert_ne!(instances[0].1, instances[1].1);
    assert!(success_types.contains(&ResolvedType::Str));
    assert!(success_types.contains(&ResolvedType::Int {
        width: IntWidth::W32,
        signed: true
    }));
    let unused = FunctionId(
        loaded
            .program
            .functions
            .iter()
            .position(|f| f.name.value == "unused")
            .unwrap(),
    );
    let facts = validated
        .body_analysis(BodyId::Function(BodyOwner::Declaration(unused)))
        .unwrap();
    assert!(facts.propagations.is_empty());
    assert_eq!(facts.standard_propagation, None);
}
