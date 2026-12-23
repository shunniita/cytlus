use super::{PROFILES, assert_accepted, sources};
use cytlus::TargetProfile;
use cytlus::modules::compile_program_with_test_alloc;

const HELPERS: &str = "import alloc; import std;
    struct Count<A> { inner: A, calls: i64 }
    impl alloc.Allocator for Count<alloc.Fixed> {
        fn alloc(self: &mut Self, n: i64) -> std.Result<alloc.Block, alloc.Error> {
            self.calls += 1;
            return self.inner.alloc(n);
        }
        fn resize(self: &mut Self, b: &mut alloc.Block, n: i64) -> std.Result<Unit, alloc.Error> {
            self.calls += 1;
            return self.inner.resize(&mut b, n);
        }
        fn free(self: &mut Self, b: alloc.Block) { self.calls += 1; self.inner.free(b); }
    }
    #[move] struct Holder { block: alloc.Block, id: i32 }
    ";

const HEAP_HELPERS: &str = "
    impl alloc.Allocator for Count<alloc.Heap> {
        fn alloc(self: &mut Self, n: i64) -> std.Result<alloc.Block, alloc.Error> {
            self.calls += 1;
            return self.inner.alloc(n);
        }
        fn resize(self: &mut Self, b: &mut alloc.Block, n: i64) -> std.Result<Unit, alloc.Error> {
            self.calls += 1;
            return self.inner.resize(&mut b, n);
        }
        fn free(self: &mut Self, b: alloc.Block) { self.calls += 1; self.inner.free(b); }
    }
    ";

/// `@` で挟んだ範囲を指す診断が `count` 件だけ出ることを確かめます。同じ型の注釈は2件になります。
fn assert_rejected(body: &str, profile: TargetProfile, expected: &str, count: usize) {
    let parts = format!("{HELPERS}{body}")
        .split('@')
        .map(str::to_owned)
        .collect::<Vec<_>>();
    assert_eq!(parts.len(), 3, "{body}");
    let (start, end) = (parts[0].len(), parts[0].len() + parts[1].len());
    let source = parts.concat();
    let failure =
        compile_program_with_test_alloc("main.cyt", &sources(&[("main.cyt", &source)]), profile)
            .unwrap_err();
    let actual: Vec<_> = failure
        .diagnostics
        .iter()
        .map(|d| (d.message.as_str(), d.span.start, d.span.end))
        .collect();
    assert_eq!(
        actual,
        vec![(expected, start, end); count],
        "{profile:?}: {body}"
    );
}

/// `body` を `a: &mut alloc.Fixed` と `b: alloc.Block` を受け取る関数の本体にします。
fn body(body: &str) -> String {
    format!(
        "{HELPERS} fn f(a: &mut alloc.Fixed, b: alloc.Block) -> std.Result<Unit, alloc.Error> {{ {body}
            return std.Result::<Unit, alloc.Error>::Ok(()); }}"
    )
}

#[test]
fn one_generic_body_serves_every_allocator_and_forwards_it() {
    let generic = "
        fn grow<A: alloc.Allocator>(a: &mut A) -> std.Result<Unit, alloc.Error> {
            let mut b = a.alloc(8)?;
            a.resize(&mut b, 16)?;
            a.free(b);
            return std.Result::<Unit, alloc.Error>::Ok(());
        }
        fn forward<A: alloc.Allocator>(a: &mut A) -> std.Result<Unit, alloc.Error> { return grow(&mut a); }
        fn use_fixed() -> std.Result<Unit, alloc.Error> {
            let mut a = alloc.fixed(64);
            forward(&mut a)?;
            alloc.finish(a);
            let mut c = Count::<alloc.Fixed> { inner: alloc.fixed(64), calls: 0 };
            forward(&mut c)?;
            let Count { inner: inner, calls: _ } = c;
            alloc.finish(inner);
            return std.Result::<Unit, alloc.Error>::Ok(());
        }";
    let heap = "
        fn use_heap() -> std.Result<Unit, alloc.Error> {
            let mut a = alloc.heap();
            forward(&mut a)?;
            let mut c = Count::<alloc.Heap> { inner: alloc.heap(), calls: 0 };
            return forward(&mut c);
        }";
    for profile in PROFILES {
        let hosted = profile == TargetProfile::Hosted;
        let source = if hosted {
            format!("{HELPERS}{HEAP_HELPERS}{generic}{heap}")
        } else {
            format!("{HELPERS}{generic}")
        };
        compile_program_with_test_alloc("main.cyt", &sources(&[("main.cyt", &source)]), profile)
            .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
    }
}

#[test]
fn blocks_and_fixed_values_move_and_leak_like_other_owned_values() {
    for profile in PROFILES {
        for source in [
            body("let c = b; a.free(c);"),
            body("a.free(b);")
                + "fn pass(b: alloc.Block) -> alloc.Block { return b; }
                fn g(a: &mut alloc.Fixed, b: alloc.Block) { a.free(pass(b)); }",
            body(
                "let mut s = Holder { block: b, id: 1 }; a.resize(&mut s.block, 4)?;
                let Holder { block: inner, id: _ } = s; a.free(inner);",
            ),
            body("let mut c = b; defer a.free(c); a.resize(&mut c, 4)?;"),
            body("let mut c = b; errdefer a.free(c); a.resize(&mut c, 4)?;"),
            body(
                "a.free(b);
                let mut own = alloc.fixed(64);
                defer alloc.finish(own);
                let mut c = own.alloc(8)?;
                defer own.free(c);
                own.resize(&mut c, 16)?;",
            ),
            body(""),
            body("let c = a.alloc(8)?; a.free(b);"),
            body("let mut c = b; c = a.alloc(8)?; a.free(c);"),
            format!("{HELPERS} fn f() {{ let a = alloc.fixed(8); }}"),
            format!("{HELPERS} fn f() {{ let mut a = alloc.fixed(8); a = alloc.fixed(8); }}"),
        ] {
            assert_accepted(&source, profile);
        }
    }
}

#[test]
fn consumed_blocks_and_allocators_cannot_be_used_again() {
    const MOVED: &str = "use of moved value";
    const DEFERRED: &str = "cannot move a value protected by defer";
    const FIELD: &str = "cannot move a field out of a struct";
    for profile in PROFILES {
        for (source, expected) in [
            (body("a.free(b); a.free(@b@);"), MOVED),
            (body("let mut c = b; a.free(c); a.resize(&mut @c@, 1)?;"), MOVED),
            (body("let c = b; a.free(@b@);"), MOVED),
            (
                "fn unused<A: alloc.Allocator>(a: &mut A, b: alloc.Block) { a.free(b); a.free(@b@); }"
                    .into(),
                MOVED,
            ),
            (
                "fn unused() { let a = alloc.fixed(8); let c = a; alloc.finish(@a@); }".into(),
                MOVED,
            ),
            (
                "fn unused() { let mut a = alloc.fixed(8); alloc.finish(a); let b = @a@.alloc(1); }"
                    .into(),
                MOVED,
            ),
            (
                "fn unused() { let a = alloc.fixed(8); alloc.finish(a); alloc.finish(@a@); }".into(),
                MOVED,
            ),
            (
                "fn dup<T: Copy>(x: T) {} fn unused(b: alloc.Block) { @dup@(b); }".into(),
                "`Block` does not satisfy built-in bound `Copy`",
            ),
            (
                "fn dup<T: Copy>(x: T) {} fn unused(a: Count<alloc.Fixed>) { @dup@(a); }".into(),
                "`Count<alloc.Fixed>` does not satisfy built-in bound `Copy`",
            ),
            (body("defer a.free(b); a.free(@b@);"), DEFERRED),
            (
                "fn unused() { let a = alloc.fixed(8); defer alloc.finish(a); let c = @a@; }".into(),
                DEFERRED,
            ),
            // 解放より後に使用終了を登録すると、使用終了が先に実行される順序になる。
            (
                body("a.free(b); let mut own = alloc.fixed(8); let c = own.alloc(1)?;
                    defer own.free(c); defer alloc.finish(@own@);"),
                DEFERRED,
            ),
            (
                "fn unused(s: &Holder, a: &mut alloc.Fixed) { a.free(@s.block@); }".into(),
                FIELD,
            ),
            (
                "fn unused(s: Holder, a: &mut alloc.Fixed) { a.free(@s.block@); }".into(),
                FIELD,
            ),
        ] {
            let source = source.strip_prefix(HELPERS).unwrap_or(&source);
            assert_rejected(source, profile, expected, 1);
        }
    }
}

#[test]
fn allocator_arguments_cannot_be_omitted() {
    for profile in PROFILES {
        for (call, expected) in [
            (
                "@use_a@(8);",
                "`use_a` takes 2 argument(s) but 1 were supplied",
            ),
            (
                "alloc.@finish@();",
                "`finish` takes 1 argument(s) but 0 were supplied",
            ),
        ] {
            let source = format!(
                "fn use_a<A: alloc.Allocator>(a: &mut A, n: i64) {{}} fn unused() {{ {call} }}"
            );
            assert_rejected(&source, profile, expected, 1);
        }
    }
}

#[test]
fn blocks_and_allocators_do_not_cross_the_c_boundary() {
    const MOVE: &str = "move types cannot be used in";
    const GENERIC: &str = "generic types cannot be used in";
    for profile in PROFILES {
        let mut types = vec![
            ("alloc.Block", MOVE),
            ("alloc.Fixed", MOVE),
            ("Holder", MOVE),
            ("Count<alloc.Fixed>", GENERIC),
        ];
        if profile == TargetProfile::Hosted {
            types.push(("alloc.Heap", MOVE));
        }
        for (ty, reason) in types {
            for (declaration, kind) in [
                ("#[export] fn g(x: @T@) {}", "exported"),
                ("#[export] fn g() -> @T@ { while true {} }", "exported"),
                ("extern \"C\" fn g(x: @T@);", "external"),
                ("extern \"C\" fn g() -> @T@;", "external"),
            ] {
                let message = format!("{reason} {kind} function types at the external C boundary");
                assert_rejected(&declaration.replace('T', ty), profile, &message, 1);
                // 配列は要素型の段階で拒否され、利用者の move 型と同じく同じ診断が2件出る。
                assert_rejected(
                    &declaration.replace('T', &format!("[{ty}; 2]")),
                    profile,
                    "array element types cannot contain move types",
                    2,
                );
            }
        }
    }
}

/// `signature` で始まる生成関数の本体を返します。
fn c_body<'a>(c: &'a str, signature: &str) -> &'a str {
    let start = c.find(&format!("{signature} {{")).expect(signature);
    &c[start..start + c[start..].find("\n}").unwrap()]
}

#[test]
fn generic_calls_resolve_to_the_passed_allocators_operations() {
    let source = "import alloc;
        fn grow<A: alloc.Allocator>(a: &mut A) {
            match (a.alloc(8)) { std.Result::Ok(b) => { a.free(b); }, std.Result::Err(_) => {} }
        }
        #[export] fn f() {
            let mut a = alloc.fixed(8);
            grow(&mut a);
            let mut h = alloc.heap();
            grow(&mut h);
        }";
    let source = format!("import std; {source}");
    let c = compile_program_with_test_alloc(
        "main.cyt",
        &sources(&[("main.cyt", &source)]),
        TargetProfile::Hosted,
    )
    .unwrap();
    // 生成した操作名は番号なので、受け手の型を持つ定義から引く。
    let operations = |receiver: &str| -> Vec<&str> {
        c.lines()
            .filter(|line| line.ends_with('{') && line.contains(&format!("({receiver} *self")))
            .map(|line| line.split('(').next().unwrap().rsplit(' ').next().unwrap())
            .collect()
    };
    for (receiver, other) in [("Fixed", "Heap"), ("Heap", "Fixed")] {
        let generic = c
            .lines()
            .find(|line| line.ends_with(&format!("({receiver} *a) {{")))
            .expect(receiver);
        let body = c_body(&c, generic.strip_suffix(" {").unwrap());
        let called = |name: &&str| body.contains(&format!("{name}("));
        assert_eq!(operations(receiver).iter().filter(|n| called(n)).count(), 2);
        assert!(!operations(other).iter().any(called));
    }
}
