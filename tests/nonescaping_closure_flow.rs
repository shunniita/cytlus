use cytlus::{CompileInput, TargetProfile, compile_with_profile};

fn check(name: &str, source: &str, expected: &str) {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let result = compile_with_profile(
            CompileInput {
                source_name: "flow.cyt",
                source,
            },
            profile,
        );
        if expected.is_empty() {
            assert!(result.is_ok(), "{name}: {result:?}");
        } else {
            let failure = result.unwrap_err();
            assert!(!failure.diagnostics.is_empty(), "{name}");
            assert!(
                failure
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains(expected)
                        && d.span.start < d.span.end
                        && d.span.end <= source.len()),
                "{name}: {failure:?}"
            );
            assert!(
                failure
                    .diagnostics
                    .iter()
                    .all(|d| !d.message.contains("not yet supported")),
                "{name}: {failure:?}"
            );
        }
    }
}

#[test]
fn capture_reads_and_child_flow_keep_the_existing_boundaries() {
    let cases = [
        (
            "sibling",
            "fn run(f:fn()->i32,y:&mut i32)->i32 { y=9; return f(); } fn main()->i32 { let mut x=3; return run(fn()->i32 { return x; }, &mut x); }",
            "",
        ),
        (
            "nested",
            "fn change(x:&mut i32)->i32 { x=9; return x; } fn run(f:fn()->i32,y:i32)->i32 { return f()+y; } fn main()->i32 { let mut x=3; return run(fn()->i32 { return x; }, change(&mut x)); }",
            "overlaps a mutable reference",
        ),
        (
            "transitive-nested",
            "fn change(x:&mut i32)->i32 { x=9; return x; } fn run(f:fn()->i32,y:i32)->i32 { return f()+y; } fn main()->i32 { let mut x=3; return run(fn()->i32 { let g=fn()->i32 { return x; }; return g(); }, change(&mut x)); }",
            "overlaps a mutable reference",
        ),
        (
            "nested-other",
            "fn change(x:&mut i32)->i32 { x=9; return x; } fn run(f:fn()->i32,y:i32)->i32 { return f()+y; } fn main()->i32 { let mut x=3; let mut y=4; return run(fn()->i32 { return x; }, change(&mut y)); }",
            "",
        ),
        (
            "copy-root-field-overlap",
            "struct Pair { a:i32, b:i32 } fn change(x:&mut i32)->i32 { x=9; return x; } fn run(f:fn()->i32,y:i32)->i32 { return f()+y; } fn main()->i32 { let mut pair=Pair { a:3,b:4 }; return run(fn()->i32 { return pair.a; },change(&mut pair.b)); }",
            "overlaps a mutable reference",
        ),
        (
            "deferred-literal-shadow",
            "fn use_it(f:fn()->i32) {} fn main()->i32 { let mut x=3; defer { use_it(fn()->i32 { return x; }); } if true { let x=5; } return 0; }",
            "earlier `defer`",
        ),
        (
            "deferred-existing-shadow",
            "fn main()->i32 { let mut x=3; let saved=fn()->i32 { return x; }; defer { let observed=saved(); } if true { let x=5; } return 0; }",
            "",
        ),
        (
            "deferred-literal-shadowed-child",
            "fn use_it(f:fn()->i32) {} fn main()->i32 { let mut x=3; defer { use_it(fn()->i32 { let x=8; return x; }); } if true { let x=5; } return 0; }",
            "",
        ),
        (
            "parent-defer-fresh-child",
            "fn use_it(f:fn()->i32) {} fn main()->i32 { let mut x=3; defer { use_it(fn()->i32 { defer { let y=x; } return x; }); } return 0; }",
            "",
        ),
        (
            "child-defer-return",
            "fn check() { let f = fn()->i32 { defer { return 3; } return 2; }; } fn main() {}",
            "`return` is not allowed inside `defer`",
        ),
        (
            "child-defer-defer",
            "fn check() { let f = fn()->i32 { defer { defer { let x=1; } } return 2; }; } fn main() {}",
            "`defer` is not allowed inside `defer`",
        ),
        (
            "parent-missing-return",
            "fn outer()->i32 { let f=fn()->i32 { return 1; }; } fn main() {}",
            "return",
        ),
        (
            "child-missing-return",
            "fn outer(b:bool)->i32 { let f=fn()->i32 { if b { return 1; } }; return 2; } fn main() {}",
            "return",
        ),
        (
            "child-local-double-move",
            "#[move] struct Handle { n: i32 } fn consume(x: Handle) {} fn check() { let f = fn()->i32 { let h=Handle { n:1 }; consume(h); consume(h); return 0; }; } fn main() {}",
            "use of moved value",
        ),
        (
            "child-local-single-move",
            "#[move] struct Handle { n: i32 } fn consume(x: Handle) {} fn check() { let f = fn()->i32 { let h=Handle { n:1 }; consume(h); return 0; }; } fn main() {}",
            "",
        ),
        (
            "child-local-move-shadow",
            "#[move] struct Handle { n: i32 } fn consume(x: Handle) {} fn outer(h:Handle)->i32 { let f=fn()->i32 { let h=Handle { n:2 }; consume(h); return 0; }; consume(h); return 3; } fn main() {}",
            "",
        ),
        (
            "short-and",
            "fn change(x:&mut i32)->i32 { x=9; return x; } fn observe(f:fn()->i32)->bool { return f()>0; } fn join(v:bool,n:i32)->i32 { if v { return n; } return 0; } fn main()->i32 { let mut x=3; if observe(fn()->i32 {return x;}) && change(&mut x)>0 { return 1; } return 0; }",
            "overlaps a mutable reference",
        ),
        (
            "short-or",
            "fn change(x:&mut i32)->i32 { x=9; return x; } fn observe(f:fn()->i32)->bool { return f()>0; } fn join(v:bool,n:i32)->i32 { if v { return n; } return 0; } fn main()->i32 { let mut x=3; if change(&mut x)>0 || observe(fn()->i32 {return x;}) { return 1; } return 0; }",
            "overlaps a mutable reference",
        ),
        (
            "if-separate",
            "fn change(x:&mut i32)->i32 { x=9; return x; } fn observe(f:fn()->i32)->bool { return f()>0; } fn join(v:bool,n:i32)->i32 { if v { return n; } return 0; } fn main()->i32 { let mut x=3; if observe(fn()->i32 {return x;}) { return change(&mut x); } return 0; }",
            "",
        ),
        (
            "nested-args",
            "fn change(x:&mut i32)->i32 { x=9; return x; } fn observe(f:fn()->i32)->bool { return f()>0; } fn join(v:bool,n:i32)->i32 { if v { return n; } return 0; } fn main()->i32 { let mut x=3; return join(observe(fn()->i32 {return x;}),change(&mut x)); }",
            "overlaps a mutable reference",
        ),
        (
            "save-then-mutate",
            "fn change(x:&mut i32)->i32 { x=9; return x; } fn observe(f:fn()->i32)->bool { return f()>0; } fn join(v:bool,n:i32)->i32 { if v { return n; } return 0; } fn main()->i32 { let mut x=3; let prev=observe(fn()->i32 {return x;}); return join(prev,change(&mut x)); }",
            "",
        ),
        (
            "borrow-independent-local",
            "struct Pair { a:i32,b:i32 } fn change(x:&mut i32)->i32 {x=9; return x;} fn main()->i32 { let mut x=3; let f=fn()->i32 { let mut y=x; return change(&mut y); }; return f(); }",
            "",
        ),
        (
            "write-field",
            "struct Pair { a:i32,b:i32 } fn change(x:&mut i32)->i32 {x=9; return x;} fn main()->i32 { let mut pair=Pair {a:3,b:4}; let f=fn()->i32 { pair.a=8; return pair.b; }; return f(); }",
            "cannot assign to a field or element of immutable variable `pair`",
        ),
        (
            "borrow-field",
            "struct Pair { a:i32,b:i32 } fn change(x:&mut i32)->i32 {x=9; return x;} fn main()->i32 { let mut pair=Pair {a:3,b:4}; let f=fn()->i32 { return change(&mut pair.b); }; return f(); }",
            "cannot create mutable reference to immutable place `pair`",
        ),
        (
            "write-index",
            "struct Pair { a:i32,b:i32 } fn change(x:&mut i32)->i32 {x=9; return x;} fn main()->i32 { let mut xs:[i32;2]=[3,4]; let f=fn()->i32 { xs[0]=9; return xs[1]; }; return f(); }",
            "cannot assign to a field or element of immutable variable `xs`",
        ),
        (
            "borrow-index",
            "struct Pair { a:i32,b:i32 } fn change(x:&mut i32)->i32 {x=9; return x;} fn main()->i32 { let mut xs:[i32;2]=[3,4]; let f=fn()->i32 { return change(&mut xs[0]); }; return f(); }",
            "cannot create mutable reference to immutable place `xs`",
        ),
        (
            "transitive-outer-shadow",
            "fn invoke(f:fn()->i32)->i32 { return f(); } fn main()->i32 { let x=2; defer { let v=invoke(fn()->i32 { let leaf=fn()->i32 {return x;}; return leaf(); }); } if true { let x=9; } return 0; }",
            "earlier `defer`",
        ),
        (
            "transitive-literal-local",
            "fn invoke(f:fn()->i32)->i32 { return f(); } fn main()->i32 { let x=2; defer { let v=invoke(fn()->i32 { let x=5; let leaf=fn()->i32 {return x;}; return leaf(); }); } if true { let x=9; } return 0; }",
            "",
        ),
        (
            "transitive-defer-local",
            "fn invoke(f:fn()->i32)->i32 { return f(); } fn main()->i32 {let x=2; defer {let x=5; let v=invoke(fn()->i32 {let leaf=fn()->i32 {return x;}; return leaf();});} if true { let x=9; } return 0;}",
            "",
        ),
        (
            "transitive-capture-registered-earlier",
            "fn invoke(f:fn()->i32)->i32 { return f(); } fn main()->i32 {let x=2; let saved=fn()->i32 {let leaf=fn()->i32 {return x;}; return leaf();}; defer {let v=invoke(saved);} if true { let x=9; } return 0;}",
            "",
        ),
        (
            "transitive-redeclare-called",
            "fn invoke(f:fn()->i32)->i32 { return f(); } fn main()->i32 {let x=2; let saved=fn()->i32 {let leaf=fn()->i32 {return x;}; return leaf();}; defer {let v=invoke(saved);} if true {let saved=3;} return 0;}",
            "earlier `defer`",
        ),
        (
            "literal-child-defer-is-independent",
            "fn invoke(f:fn()->i32)->i32 { return f(); } fn main()->i32 { let x=2; defer { let v=invoke(fn()->i32 { let x=8; defer {let y=x;} return x; }); } if true { let x=9; } return 0; }",
            "",
        ),
        (
            "inner-registered-lifetime",
            "fn invoke(f:fn()->i32)->i32 { return f(); } fn main()->i32 {let f=fn()->i32 {let x=3; defer {let v=invoke(fn()->i32 {return x;});} if true { let x=9; } return 0;}; return f();}",
            "earlier `defer`",
        ),
        (
            "child-defer-move-twice",
            "#[move] struct Handle { n:i32 } fn consume(h:Handle) {} fn main()->i32 {let f=fn()->i32 { let h=Handle{n:1}; defer consume(h); consume(h); return 3; }; return f(); }",
            "protected by defer",
        ),
        (
            "child-defer-single-move",
            "#[move] struct Handle { n:i32 } fn consume(h:Handle) {} fn main()->i32 {let f=fn()->i32 { let h=Handle{n:1}; defer consume(h); return 3; }; return f(); }",
            "",
        ),
        (
            "child-defer-outer-name",
            "#[move] struct Handle { n:i32 } fn consume(h:Handle) {} fn main()->i32 {let f=fn()->i32 { let h=Handle{n:1}; defer consume(h); return 3; }; let h=Handle{n:2}; consume(h); return f(); }",
            "",
        ),
        (
            "child-reassign-after-move",
            "#[move] struct Handle { n:i32 } fn consume(h:Handle) {} fn main()->i32 {let f=fn()->i32 { let mut h=Handle{n:1}; consume(h); h=Handle{n:2}; consume(h);return 0; }; return f(); }",
            "",
        ),
        (
            "child-branch-move",
            "#[move] struct Handle { n:i32 } fn consume(h:Handle) {} fn main()->i32 {let f=fn()->i32 { let h=Handle{n:1}; if true {consume(h);} consume(h); return 0; }; return f(); }",
            "use of moved value",
        ),
        (
            "defer-local-later",
            "fn take(f: fn() -> i32) {} fn main() { let x = 2; defer { take(fn() -> i32 { return x; }); let x = 5; } }",
            "",
        ),
        (
            "child-move-after-capture",
            "#[move] struct Handle { n:i32 } fn consume(h:Handle) {} fn main() { let x=2; let f=fn()->i32 { let h=Handle{n:1}; let y=x; consume(h); consume(h); return y; }; }",
            "use of moved value",
        ),
        (
            "child-move-after-nested-literal",
            "#[move] struct Handle { n:i32 } fn consume(h:Handle) {} fn main() { let x=2; let f=fn()->i32 { let g=fn()->i32 {return x;}; let h=Handle{n:1}; consume(h); consume(h); return g(); }; }",
            "use of moved value",
        ),
        (
            "parent-move-after-literal",
            "#[move] struct Handle { n:i32 } fn consume(h:Handle) {} fn main() { let f=fn()->Unit {}; let h=Handle{n:1}; consume(h); consume(h); }",
            "use of moved value",
        ),
    ];
    let failures: Vec<_> = cases
        .into_iter()
        .filter_map(|(name, source, want)| {
            std::panic::catch_unwind(|| check(name, source, want))
                .err()
                .map(|_| name)
        })
        .collect();
    assert!(failures.is_empty(), "failed cases: {failures:?}");
}

#[test]
fn flow_errors_point_to_the_capture_use_move_or_shadow_declaration() {
    for (source, needle, offset, length, message) in [
        (
            "fn change(x: &mut i32) -> i32 { return x; } fn run(f: fn() -> i32, y: i32) {} fn main() { let mut x=1; run(fn() -> i32 { return x; }, change(&mut x)); }",
            "return x; },",
            7,
            1,
            "overlaps a mutable reference",
        ),
        (
            "struct Pair { a:i32, b:i32 } fn change(x: &mut i32) -> i32 { return x; } fn run(f: fn() -> i32, y: i32) {} fn main() { let mut pair=Pair{a:1,b:2}; run(fn() -> i32 { return pair.a; }, change(&mut pair.b)); }",
            "return pair.a",
            7,
            4,
            "overlaps a mutable reference",
        ),
        (
            "#[move] struct Handle { n:i32 } fn consume(h:Handle) {} fn main() { let f=fn()->Unit { let h=Handle{n:1}; consume(h); consume(h); }; }",
            "h); };",
            0,
            1,
            "use of moved value",
        ),
        (
            "fn take(f:fn()->i32) {} fn main() { let x=1; defer take(fn()->i32 { return x; }); if true { let x=2; } }",
            "let x=2",
            4,
            1,
            "earlier `defer`",
        ),
    ] {
        let start = source.find(needle).unwrap() + offset;
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let failure = compile_with_profile(
                CompileInput {
                    source_name: "position.cyt",
                    source,
                },
                profile,
            )
            .unwrap_err();
            assert!(
                failure
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains(message)
                        && d.span == cytlus::diagnostic::Span::new(start, start + length)),
                "{failure:?}"
            );
        }
    }
}

#[test]
fn generic_signatures_preserve_known_move_paths_in_each_body() {
    let definitions = "#[move] struct Handle { v:i32 } fn eat(h:Handle){} fn id<T>(n:i32)->i32{return n;} fn pass<T>(x:T)->T{return x;} fn look<T>(v:&T){} ";
    for (body, expected, variable) in [
        ("id::<i32>(4); eat(h); eat(h);", "use of moved value", "h"),
        ("eat(h); eat(h); id::<i32>(4);", "use of moved value", "h"),
        ("eat(h); id::<i32>(4); eat(h);", "use of moved value", "h"),
        (
            "let y:i32=id::<i32>(4); eat(h); eat(h);",
            "use of moved value",
            "h",
        ),
        (
            "if n==1 {eat(h);} id::<i32>(4); eat(h);",
            "use of moved value",
            "h",
        ),
        ("if n==1 {eat(h);return 1;} id::<i32>(4); eat(h);", "", ""),
        ("eat(h); id::<i32>(4); h=Handle{v:4}; eat(h);", "", ""),
        (
            "if n==1 {id::<i32>(4);} eat(h); eat(h);",
            "use of moved value",
            "h",
        ),
        (
            "id::<i32>(4); if n==1 {eat(h);return 1;} else {eat(h);return 2;} eat(h);",
            "",
            "",
        ),
        (
            "defer eat(h); id::<i32>(4); eat(h);",
            "protected by defer",
            "h",
        ),
        (
            "let saved=pass::<Handle>(h); eat(h);",
            "use of moved value",
            "h",
        ),
        (
            "let saved=pass::<Handle>(h); eat(saved); eat(saved);",
            "use of moved value",
            "saved",
        ),
        (
            "let saved:Handle=pass::<Handle>(h); eat(saved); eat(saved);",
            "use of moved value",
            "saved",
        ),
        ("look::<Handle>(&h); eat(h);", "", ""),
        (
            "let other=Handle{v:5}; let saved=pass::<Handle>(other); eat(h); eat(h);",
            "use of moved value",
            "h",
        ),
        ("h=pass::<Handle>(h); eat(h);", "", ""),
    ] {
        for context in [
            "ordinary",
            "literal",
            "nested",
            "unused generic",
            "instance",
        ] {
            let body = format!("let mut h=Handle{{v:2}}; {body} return 0;");
            let source = match context {
                "ordinary" => format!(
                    "{definitions} fn run(n:i32)->i32 {{{body}}} fn main()->i32 {{return run(1);}}"
                ),
                "literal" => format!(
                    "{definitions} fn main()->i32 {{let cb=fn(n:i32)->i32 {{{body}}}; return cb(1);}}"
                ),
                "nested" => format!(
                    "{definitions} fn main()->i32 {{let outer=fn()->i32 {{let cb=fn(n:i32)->i32 {{{body}}}; return cb(1);}}; return outer();}}"
                ),
                "unused generic" => format!(
                    "{definitions} fn run<T>(ignored:T)->i32 {{let cb=fn(n:i32)->i32 {{{body}}}; return cb(1);}} fn main() {{}}"
                ),
                "instance" => format!(
                    "{definitions} fn run<T>(ignored:T)->i32 {{let cb=fn(n:i32)->i32 {{{body}}}; return cb(1);}} fn main()->i32 {{return run::<i32>(1);}}"
                ),
                _ => unreachable!(),
            };
            for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
                let result = compile_with_profile(
                    CompileInput {
                        source_name: "generic-flow.cyt",
                        source: &source,
                    },
                    profile,
                );
                if expected.is_empty() {
                    assert!(result.is_ok(), "{source}: {result:?}");
                } else {
                    let errors = result.unwrap_err().diagnostics;
                    let start = source.rfind(&format!("eat({variable})")).unwrap() + 4;
                    assert!(
                        errors.iter().any(|d| d.message.contains(expected)
                            && d.span
                                == cytlus::diagnostic::Span::new(start, start + variable.len())),
                        "{source}: {errors:?}"
                    );
                    assert!(
                        errors
                            .iter()
                            .all(|d| !d.message.contains("not yet supported")),
                        "{source}: {errors:?}"
                    );
                }
            }
        }
    }
}
