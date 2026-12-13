use super::*;
use crate::modules::{InMemoryModuleSource, load_for_compilation};
use crate::types::{BodyId, BodyOwner, EvaluationTempKind, TempRole};

fn analyze(files: &[(&str, &str)], check: impl FnOnce(&ValidatedProgram<'_>)) {
    let mut sources = InMemoryModuleSource::new();
    for &(path, source) in files {
        sources.add_file(path, source);
    }
    let (mut loaded, standard) = load_for_compilation("main.cyt", &sources).unwrap();
    let checked = standard.map(|standard| crate::checked_operations::attach(&mut loaded, standard));
    let validated = crate::validated::analyze_program(&loaded.program, checked, None).unwrap();
    check(&validated);
}

fn function_body(validated: &ValidatedProgram<'_>, name: &str) -> BodyId {
    BodyId::Function(BodyOwner::Concrete(
        validated
            .defined_functions()
            .find(|(_, f)| f.name.value == name)
            .unwrap()
            .0,
    ))
}

#[test]
fn unit_calls_materialize_once_only_in_value_contexts() {
    let source = r#"
        extern "C" fn log_text(text: str);
        fn plain() {}
        fn generic<T>() -> Unit {}
        fn next() -> i32 { return 1; }
        fn pair(a: i32, b: i32) {}
        struct S { x: i32 }
        impl S {
            fn touch(s: &Self) {}
            fn update(s: &Self, a: i32, b: i32) {}
        }
        fn run(f: fn() -> Unit, s: S, text: str) {
            plain();
            generic::<i32>();
            log_text(text);
            f();
            s.touch();
            pair(next(), next());
            s.update(next(), next());
        }
    "#;
    analyze(&[("main.cyt", source)], |validated| {
        let body = function_body(validated, "run");
        let statements = &validated.body_ast(body).1.statements;
        let calls = [
            ("plain(", false),
            ("cytlus_generic_fn_", false),
            ("cytlus_extern_log_text(", false),
            ("f.cytlus_call(", false),
            ("cytlus_impl_fn_", false),
            ("pair(", true),
            ("cytlus_impl_fn_", true),
        ];
        assert_eq!(statements.len(), calls.len());
        for (statement, (callee, ordered)) in statements.iter().zip(calls) {
            let Statement::Expression { expression, .. } = statement else {
                panic!("expected a call statement")
            };
            let mut generator = CodeGenerator::new(validated);
            generator.current_body = Some(body);
            generator.generate_expression_statement(expression);
            assert_eq!(generator.output.len(), 1);
            let raw = generator.output[0].strip_suffix(';').unwrap();
            assert_eq!(raw.matches(callee).count(), 1, "{raw}");
            assert!(
                !raw.contains("((unsigned char)0)") && !raw.starts_with("(void)"),
                "{raw}"
            );
            if callee == "cytlus_extern_log_text(" {
                assert_eq!(raw.matches("cytlus_str_c_string(").count(), 1, "{raw}");
            }
            if ordered {
                assert!(
                    generator
                        .ordered_value_captures(expression.span())
                        .is_some()
                );
                assert_eq!(raw.matches("next()").count(), 2, "{raw}");
                assert!(
                    raw.find("next()").unwrap() < raw.find(callee).unwrap(),
                    "{raw}"
                );
            }
            let mut value_generator = CodeGenerator::new(validated);
            value_generator.current_body = Some(body);
            let value = value_generator.evaluate_expression(expression);
            assert!(value_generator.output.is_empty());
            let expected = format!("({raw}, ((unsigned char)0))");
            assert_eq!(
                in_context(value.clone(), CExprContext::AssignmentValue),
                expected
            );
            assert_eq!(
                in_context(
                    value,
                    CExprContext::Operand {
                        parent: CExprForm::Binary(CBinaryOp::Eq),
                        side: OperandSide::Left,
                    }
                ),
                expected
            );
        }
    });
}

#[test]
fn unit_match_as_a_value_keeps_each_call_in_its_conditional_arm() {
    let source = "
        fn first() {}
        fn second() {}
        fn run(c: bool) { (match (c) { true => first(), false => second() }); }
    ";
    analyze(&[("main.cyt", source)], |validated| {
        let body = function_body(validated, "run");
        let Statement::Expression { expression, .. } = &validated.body_ast(body).1.statements[0]
        else {
            panic!("expected a match expression")
        };
        let mut generator = CodeGenerator::new(validated);
        generator.current_body = Some(body);
        let value = generator.evaluate_expression(expression);
        assert!(generator.output.is_empty());
        assert_eq!(value.form, CExprForm::Comma);
        assert_eq!(
            value.text.split_once(" ? ").unwrap().1,
            "(first(), ((unsigned char)0)) : (second(), ((unsigned char)0))"
        );
    });
}

#[test]
fn unit_calls_keep_inner_chain_types_and_skip_replaced_results() {
    let source = "
        fn next() -> i32 { return 1; }
        fn middle(n: i32) -> bool { return n == 1; }
        fn outer(flag: bool) { if flag {} }
        fn run() { outer(middle(next())); }
    ";
    analyze(&[("main.cyt", source)], |validated| {
        let body = function_body(validated, "run");
        let mut generator = CodeGenerator::new(validated);
        generator.current_body = Some(body);
        let Statement::Expression { expression, .. } = &validated.body_ast(body).1.statements[0]
        else {
            panic!("expected a call statement")
        };
        let Expression::Call { arguments, .. } = expression else {
            panic!("expected a direct call")
        };
        assert_eq!(
            generator.expression_type(arguments[0].span()),
            Some(&ResolvedType::Bool)
        );
        assert_eq!(
            generator.expression_in(expression, CExprContext::AssignmentValue),
            "(outer(middle(next())), ((unsigned char)0))"
        );
        let saved = CExpr {
            text: "saved".into(),
            form: CExprForm::Atom,
        };
        let value =
            generator.render_expression_with(expression, &[(expression.span(), saved)], true);
        assert_eq!(value.text, "saved");
        assert_eq!(value.form, CExprForm::Atom);
    });
}

#[test]
fn unit_calls_with_propagation_emit_once_after_the_failure_return() {
    let source = r#"
        import std;
        struct S { x: i32 }
        impl S { fn touch(s: &Self, x: i32) {} }
        fn next() -> i32 { return 1; }
        fn pair(a: i32, b: i32) {}
        fn run(s: S, r: std.Result<i32, u8>) -> std.Result<i32, u8> {
            s.touch(r?);
            pair(next(), r?);
            return r;
        }
    "#;
    analyze(&[("main.cyt", source)], |validated| {
        let body = function_body(validated, "run");
        for (index, callee) in ["cytlus_impl_fn_", "pair("].into_iter().enumerate() {
            let Statement::Expression { expression, .. } =
                &validated.body_ast(body).1.statements[index]
            else {
                panic!("expected a call statement")
            };
            let mut statement = CodeGenerator::new(validated);
            statement.current_body = Some(body);
            statement.generate_expression_statement(expression);
            let code = statement.output.join("\n");
            assert_eq!(code.matches(callee).count(), 1, "{code}");
            assert!(!code.contains("((unsigned char)0)"), "{code}");
            assert!(
                code.find("return ").unwrap() < code.find(callee).unwrap(),
                "{code}"
            );
            if index == 1 {
                assert_eq!(code.matches("next()").count(), 1, "{code}");
                assert!(
                    code.find("next()").unwrap() < code.find("if (").unwrap(),
                    "{code}"
                );
            }
            let mut value_generator = CodeGenerator::new(validated);
            value_generator.current_body = Some(body);
            let value = value_generator.evaluate_expression(expression);
            assert_eq!(value.text, "((unsigned char)0)");
            assert_eq!(value.form, CExprForm::Atom);
            assert_eq!(value_generator.output, statement.output);
        }
    });
}

#[test]
fn propagation_names_cover_real_requests_without_user_or_body_collisions() {
    let source = r#"
        import std;
        fn read(a:&i32,b:i32){} fn write(a:&mut i32,b:i32){} fn slice(a:&[i32],b:i32){}
        fn work<T>(cytlus_temp0:T,r:std.Result<i32,u8>,rows:[[i32;2];2])->std.Result<T,u8>{
            let cytlus_return_0=0;
            let mut n=1; let a=n+r?;
            read(&rows[0][0],r?); write(&mut n,r?); slice(&rows[0],r?); n+=r?;
            let literal=fn(cytlus_closure_temp_0_0:i32,x:std.Result<i32,u8>)->std.Result<bool,u8>{
                let cytlus_closure_return=0;
                let rows:[[i32;2];2]=[[1,2],[3,4]]; let mut local=1;
                read(&rows[0][0],x?); write(&mut local,x?); slice(&rows[0],x?); local+=x?;
                let nested=fn(y:std.Result<i32,u16>)->std.Result<u8,u16>{let n=y?;return std.Result::<u8,u16>::Ok(1u8);};
                return std.Result::<bool,u8>::Ok(x?>cytlus_closure_temp_0_0);
            };
            return std.Result::<T,u8>::Ok(cytlus_temp0);
        }
        fn main(){work::<i32>(1,std.Result::<i32,u8>::Ok(2),[[1,2],[3,4]]);work::<bool>(true,std.Result::<i32,u8>::Ok(2),[[1,2],[3,4]]);}
    "#;
    analyze(&[("main.cyt", source)], |validated| {
        let mut generator =
            CodeGenerator::new(validated).with_keep_set(KeepSet::compute(validated));
        let mut occupied = std::collections::HashMap::new();
        let mut kinds = std::collections::HashSet::new();
        let mut literal_kinds = std::collections::HashSet::new();
        let mut return_names = std::collections::HashSet::new();
        let mut root_return_types = Vec::new();
        let mut work_count = 0;
        let mut literal_count = 0;
        let mut bodies = Vec::new();
        for (id, f) in validated.defined_functions() {
            if f.name.value == "work" {
                work_count += 1;
                root_return_types.push(validated.function_signature(id).return_type.clone());
                bodies.push(BodyId::Function(BodyOwner::Concrete(id)));
            }
        }
        for names in &generator.names.closures.bodies {
            bodies.push(names.body);
            literal_count += 1;
        }
        assert_eq!(work_count, 2);
        assert_eq!(literal_count, 4);
        assert_ne!(root_return_types[0], root_return_types[1]);
        for body in bodies {
            generator.current_body = Some(body);
            let (return_name, return_type) = generator.body_return();
            assert!(return_names.insert(return_name.to_owned()));
            assert_ne!(return_name, "cytlus_return_0");
            assert_ne!(return_name, "cytlus_closure_return");
            let result = validated
                .body_analysis(body)
                .unwrap()
                .standard_result
                .unwrap();
            assert_eq!(*return_type, ResolvedType::Enum(result.enum_id));
            for request in validated.body_evaluation_temp_requests(body).unwrap() {
                if request.key.role == TempRole::PropagationInput {
                    let proof = validated.propagation_at(body, request.key.owner).unwrap();
                    assert_eq!(request.ty, ResolvedType::Enum(proof.input.enum_id));
                }
                let name = generator
                    .try_body_temp(request.key)
                    .expect("planned storage has a C name");
                assert_ne!(name, "cytlus_temp0");
                assert_ne!(name, "cytlus_closure_temp_0_0");
                assert_ne!(name, return_name);
                if let Some(prior_body) = occupied.insert(name.to_owned(), body) {
                    assert_eq!(prior_body, body, "different bodies cannot share storage");
                }
                let ty = match request.kind {
                    EvaluationTempKind::Value => CTempType::Value(request.ty.clone()),
                    EvaluationTempKind::PlacePointer => CTempType::PlacePointer(request.ty.clone()),
                    EvaluationTempKind::ReadOnlyPlacePointer => {
                        CTempType::ReadOnlyPlacePointer(request.ty.clone())
                    }
                };
                let declarations = match body {
                    BodyId::Function(BodyOwner::Concrete(id)) => {
                        generator.names.evaluation_temps_in(id)
                    }
                    BodyId::Literal { .. } => &generator.names.closures.body(body).temps,
                    _ => unreachable!(),
                };
                assert!(declarations.contains(&(name.to_owned(), ty.clone())));
                let declaration = c_temp_declarator(&ty, name, validated, &generator.names);
                assert!(!declaration.is_empty());
                let kind = match (&request.kind, &request.ty) {
                    (EvaluationTempKind::Value, ResolvedType::Slice { .. }) => "slice",
                    (EvaluationTempKind::Value, _) => "value",
                    (EvaluationTempKind::PlacePointer, _) => "address",
                    (EvaluationTempKind::ReadOnlyPlacePointer, _) => "readonly",
                };
                kinds.insert(kind);
                if matches!(body, BodyId::Literal { .. }) {
                    literal_kinds.insert(kind);
                }
            }
            let declaration = c_declarator(return_type, return_name, validated, &generator.names);
            let return_name = return_name.to_owned();
            generator.defer_frames.push(DeferFrame {
                reached: vec![RenderedDefer {
                    condition: DeferCondition::Always,
                    lines: vec!["cleanup();".into()],
                }],
            });
            generator.generate_prepared_return(Some(CExpr {
                text: "prepared_result".into(),
                form: CExprForm::Atom,
            }));
            assert_eq!(
                generator.output,
                [
                    "{".to_owned(),
                    format!("    {declaration} = prepared_result;"),
                    "    cleanup();".into(),
                    format!("    return {return_name};"),
                    "}".into()
                ]
            );
            generator.defer_frames.clear();
            generator.output.clear();
        }
        assert_eq!(
            kinds,
            ["slice", "value", "address", "readonly"]
                .into_iter()
                .collect()
        );
        assert!(occupied.len() > 4);
        assert_eq!(literal_kinds, kinds);
    });
}

#[test]
fn propagation_dependencies_follow_only_live_bodies_and_operand_calls() {
    analyze(
        &[
            (
                "main.cyt",
                "import std; import lib; import unused; fn main(){lib.live();}",
            ),
            (
                "lib.cyt",
                r#"
            import std;
            struct Payload{n:i32} pub struct Fault{n:u8} struct Dead{n:i32}
            pub struct Flag{yes:bool} struct Byte{n:u8}
            fn input()->std.Result<Payload,Fault>{return std.Result::<Payload,Fault>::Ok(Payload{n:1});}
            fn hidden()->std.Result<Dead,u16>{return std.Result::<Dead,u16>::Ok(Dead{n:1});}
            pub fn live()->std.Result<Flag,Fault>{
                let literal=fn()->std.Result<Byte,Fault>{let payload=input()?;return std.Result::<Byte,Fault>::Ok(Byte{n:1u8});};
                let n=literal()?;return std.Result::<Flag,Fault>::Ok(Flag{yes:n.n>0u8});
            }
            pub fn unused()->std.Result<bool,u16>{
                let literal=fn()->std.Result<u8,u16>{let payload=hidden()?;return std.Result::<u8,u16>::Ok(1u8);};
                literal()?;return std.Result::<bool,u16>::Ok(true);
            }
        "#,
            ),
            (
                "unused.cyt",
                r#"
                import std;
                pub struct Excluded{n:i32} pub struct Lost{n:u16}
                fn seed()->std.Result<Excluded,Lost>{return std.Result::<Excluded,Lost>::Ok(Excluded{n:1});}
                pub fn abandoned()->std.Result<bool,Lost>{
                    let literal=fn()->std.Result<u8,Lost>{let value=seed()?;return std.Result::<u8,Lost>::Ok(1u8);};
                    literal()?;return std.Result::<bool,Lost>::Ok(true);
                }
                "#,
            ),
        ],
        |validated| {
            let kept = KeepSet::compute(validated);
            let mut live_literal = None;
            let mut dead_literals = Vec::new();
            for (id, f) in validated.defined_functions() {
                let live = matches!(f.name.value.as_str(), "main" | "live" | "input");
                assert_eq!(kept.keeps_function(id), live, "{}", f.name.value);
                let body = BodyId::Function(BodyOwner::Concrete(id));
                assert_eq!(kept.keeps_body(body), live);
                for &(_, child) in &validated.body_analysis(body).unwrap().children {
                    assert_eq!(kept.keeps_body(child), live);
                    if live {
                        live_literal = Some(child);
                    } else {
                        dead_literals.push(child);
                    }
                }
            }
            for body in [function_body(validated, "live"), live_literal.unwrap()] {
                for (_, proof) in &validated.body_analysis(body).unwrap().propagations {
                    for ty in [
                        ResolvedType::Enum(proof.input.enum_id),
                        ResolvedType::Enum(proof.output.enum_id),
                        proof.success_type.clone(),
                        proof.failure.error_type().unwrap().clone(),
                    ] {
                        assert!(kept.keeps_type(&ty), "required type {ty:?}");
                    }
                }
            }
            assert_eq!(dead_literals.len(), 2);
            for dead_literal in dead_literals {
                for (_, proof) in &validated.body_analysis(dead_literal).unwrap().propagations {
                    assert!(!kept.keeps_type(&ResolvedType::Enum(proof.input.enum_id)));
                    assert!(!kept.keeps_type(&proof.success_type));
                }
            }
            for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
                let mut generator = CodeGenerator::with_profile(validated, profile)
                    .with_keep_set(KeepSet::compute(validated));
                assert_eq!(generator.names.closures.bodies.len(), 1);
                assert_eq!(
                    generator.names.closures.bodies[0].body,
                    live_literal.unwrap()
                );
                generator.generate_declarations();
            }
        },
    );
}

#[test]
fn prepared_return_preserves_context_cleanup_order_and_frames() {
    analyze(
        &[(
            "main.cyt",
            "import std; fn f()->std.Result<i32,u8>{return std.Result::<i32,u8>::Ok(0);}",
        )],
        |validated| {
            for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
                let mut generator = CodeGenerator::with_profile(validated, profile);
                generator.current_body = Some(function_body(validated, "f"));
                generator.defer_frames.push(DeferFrame::default());
                let value = CExpr {
                    text: "before(), result".into(),
                    form: CExprForm::Comma,
                };
                generator.generate_prepared_return(Some(value.clone()));
                assert_eq!(generator.output, ["return before(), result;"]);
                generator.output.clear();
                generator.defer_frames = vec![
                    DeferFrame {
                        reached: vec![RenderedDefer {
                            condition: DeferCondition::Always,
                            lines: vec!["outer();".into()],
                        }],
                    },
                    DeferFrame {
                        reached: vec![
                            RenderedDefer {
                                condition: DeferCondition::Always,
                                lines: vec!["inner();".into()],
                            },
                            RenderedDefer {
                                condition: DeferCondition::OnError,
                                lines: vec!["error();".into()],
                            },
                        ],
                    },
                ];
                let (name, ty) = generator.body_return();
                let name = name.to_owned();
                let declaration = c_declarator(ty, &name, validated, &generator.names);
                let result = validated
                    .body_analysis(generator.body_context())
                    .unwrap()
                    .standard_result
                    .unwrap();
                let expected = vec![
                    "{".to_owned(),
                    format!("    {declaration} = (before(), result);"),
                    format!(
                        "    if ({name}.{} == UINT64_C({})) {{",
                        generator.names.enum_tag_member(),
                        result.err_variant.0
                    ),
                    "        error();".into(),
                    "    }".into(),
                    "    inner();".into(),
                    "    outer();".into(),
                    format!("    return {name};"),
                    "}".into(),
                ];
                generator.generate_prepared_return(Some(value.clone()));
                assert_eq!(generator.output, expected);
                assert_eq!(generator.defer_frames.len(), 2);
                assert_eq!(generator.defer_frames[0].reached.len(), 1);
                assert_eq!(generator.defer_frames[1].reached.len(), 2);
                generator.output.clear();
                generator.generate_prepared_return(Some(value));
                assert_eq!(
                    generator.output, expected,
                    "other control-flow branches retain the same cleanup stack"
                );
            }
        },
    );
}

#[test]
fn prepared_void_return_runs_cleanup_without_return_storage() {
    analyze(&[("main.cyt", "fn f() {}")], |validated| {
        let mut generator = CodeGenerator::new(validated);
        generator.current_body = Some(function_body(validated, "f"));
        generator.generate_prepared_return(None);
        assert_eq!(generator.output, ["return;"]);
        generator.output.clear();
        generator.defer_frames.push(DeferFrame {
            reached: vec![RenderedDefer {
                condition: DeferCondition::Always,
                lines: vec!["cleanup();".into()],
            }],
        });
        generator.generate_prepared_return(None);
        assert_eq!(generator.output, ["cleanup();", "return;"]);
        assert_eq!(generator.defer_frames[0].reached.len(), 1);
    });
}
