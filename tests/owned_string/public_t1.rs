use super::*;
use cytlus::diagnostic::Span;

fn rejected(run: &Path, name: &str, annotated: &str, marked: &str, message: &str) {
    let annotated = format!("import string; import alloc; import std; {annotated} fn main() {{}}");
    let at = annotated.find('@').expect("diagnostic marker");
    let source = annotated.replacen('@', "", 1);
    assert!(source[at..].starts_with(marked));
    let expected = [Diagnostic::new(message, Span::new(at, at + marked.len()))];
    for profile in PROFILES {
        reject_both(
            &run.join(name).join(format!("{profile:?}")),
            &source,
            &expected,
            profile,
        );
    }
}

#[test]
fn public_owned_string_t1_rejects_every_protected_boundary() {
    let run = run_directory("t1-rejections");
    for (name, body, marked, message) in [
        (
            "construct",
            "fn f() { string.@String { len: 0 }; }",
            "String",
            "`string.String` cannot be constructed directly; use the string operations",
        ),
        (
            "destructure",
            "fn f(s: string.String) { let @string.String { .. } = s; }",
            "string.String",
            "`string.String` cannot be destructured; use the string operations",
        ),
        (
            "block",
            "fn f(s: &string.String) { s.@block; }",
            "block",
            "`string.String` does not expose field `block`; use the string operations",
        ),
        (
            "len-write",
            "fn f(s: &mut string.String) { @s.len = 0; }",
            "s.len",
            "the length of a `string.String` cannot be assigned; change it with the string operations",
        ),
        (
            "len-ref",
            "fn take(v: &i64) {} fn f(s: &string.String) { take(@&s.len); }",
            "&",
            "reference argument requires a place; the length of a `string.String` is not a place",
        ),
        (
            "capacity-write",
            "fn f(s: &mut string.String) { @s.capacity = 0; }",
            "s.capacity",
            "the capacity of a `string.String` cannot be assigned; change it with the string operations",
        ),
        (
            "capacity-ref",
            "fn take(v: &i64) {} fn f(s: &string.String) { take(@&s.capacity); }",
            "&",
            "reference argument requires a place; the capacity of a `string.String` is not a place",
        ),
        (
            "index-write",
            "fn f(s: &mut string.String) { @s[0] = 65; }",
            "s[0]",
            "the byte of a `string.String` cannot be assigned; change it with the string operations",
        ),
        (
            "index-ref",
            "fn take(v: &u8) {} fn f(s: &string.String) { take(@&s[0]); }",
            "&",
            "reference argument requires a place; the byte of a `string.String` is not a place",
        ),
        (
            "bytes-mut",
            "fn take(v: &[u8]) {} fn f(s: &mut string.String) { take(@&mut s.bytes); }",
            "&mut s.bytes",
            "the bytes of a `String` cannot be modified",
        ),
        (
            "str",
            "fn f(s: string.String) { let t: str = @s; }",
            "s",
            "expected `str`, found `String`",
        ),
        (
            "double-free",
            "fn f(a: &mut alloc.Fixed, s: string.String) { string.free(&mut a, s); string.free(&mut a, @s); }",
            "s",
            "use of moved value",
        ),
        (
            "after-free",
            "fn f(a: &mut alloc.Fixed, s: string.String) { string.free(&mut a, s); @s.len; }",
            "s.len",
            "use of moved value",
        ),
        (
            "moved-generic",
            "fn keep<T>(s: T) -> T { return s; } fn f(a: &mut alloc.Fixed, s: string.String) { let moved = keep(s); string.free(&mut a, moved); string.free(&mut a, @s); }",
            "s",
            "use of moved value",
        ),
        (
            "c-argument",
            "extern \"C\" fn take(s: @string.String);",
            "string.String",
            "move types cannot be used in external function types at the external C boundary",
        ),
        (
            "c-return",
            "extern \"C\" fn make() -> @string.String;",
            "string.String",
            "move types cannot be used in external function types at the external C boundary",
        ),
        (
            "export-argument",
            "#[export] fn take(s: @string.String) {}",
            "string.String",
            "move types cannot be used in exported function types at the external C boundary",
        ),
        (
            "export-return",
            "#[export] fn make() -> @string.String { return make(); }",
            "string.String",
            "move types cannot be used in exported function types at the external C boundary",
        ),
    ] {
        rejected(&run, name, body, marked, message);
    }
    for (name, call) in [
        ("push", "string.push(&mut a, &mut @s, \"x\");"),
        ("push-char", "string.push_char(&mut a, &mut @s, 'x');"),
        ("reserve", "string.reserve(&mut a, &mut @s, 1);"),
        ("clear", "string.clear(&mut @s);"),
    ] {
        for parameter in ["s: string.String", "s: &string.String"] {
            rejected(
                &run,
                &format!("immutable-{name}-{}", parameter.contains('&')),
                &format!("fn f(a: &mut alloc.Fixed, {parameter}) {{ {call} }}"),
                "s",
                "cannot create mutable reference to immutable place `s`",
            );
        }
        rejected(
            &run,
            &format!("binding-{name}"),
            &format!(
                "fn f(a: &mut alloc.Fixed, original: string.String) {{ let s = original; {call} }}"
            ),
            "s",
            "cannot create mutable reference to immutable place `s`",
        );
    }
    for bound in ["Copy", "Eq", "Ord"] {
        rejected(
            &run,
            bound,
            &format!("fn require<T: {bound}>(s: T) {{}} fn f(s: string.String) {{ @require(s); }}"),
            "require",
            &format!("`String` does not satisfy built-in bound `{bound}`"),
        );
    }
    let definitions = "struct Holder { text: string.String } fn make() -> string.String { return make(); } fn make_holder() -> Holder { return Holder { text: make() }; } fn show(v: strview) {}";
    for (name, expression, marked, purpose) in [
        (
            "temporary-len",
            "@make().len;",
            "make()",
            "reading its length",
        ),
        (
            "temporary-field",
            "@make_holder().text.len;",
            "make_holder().text",
            "reading its length",
        ),
        (
            "temporary-view",
            "show(&@make());",
            "make()",
            "borrowing it",
        ),
        (
            "temporary-for",
            "for c in @make() {}",
            "make()",
            "iterating over it",
        ),
        (
            "temporary-compare",
            "@make() == \"a\";",
            "make()",
            "comparing it",
        ),
    ] {
        rejected(
            &run,
            name,
            &format!("{definitions} fn f() {{ {expression} }}"),
            marked,
            &format!("bind the `string.String` to a variable before {purpose}"),
        );
    }
    rejected(
        &run,
        "temporary-create",
        "fn f(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> { @string.create(&mut a, 0)?.len; return std.Result::<Unit, alloc.Error>::Ok(()); }",
        "string.create(&mut a, 0)?",
        "bind the `string.String` to a variable before reading its length",
    );
    let source = "import string; fn f(s: &mut string.String) { s.capacity = 1; s.len = 0; s.block; } fn main() {}";
    let expected: Vec<_> = [
        ("s.capacity", "the capacity of a `string.String` cannot be assigned; change it with the string operations"),
        ("s.len", "the length of a `string.String` cannot be assigned; change it with the string operations"),
        ("block", "`string.String` does not expose field `block`; use the string operations"),
    ].into_iter().map(|(marked, message)| {
        let at = source.find(marked).unwrap();
        Diagnostic::new(message, Span::new(at, at + marked.len()))
    }).collect();
    for profile in PROFILES {
        reject_both(
            &run.join("diagnostic-order").join(format!("{profile:?}")),
            source,
            &expected,
            profile,
        );
    }
    println!("public owned-string T1 evidence: {}", run.display());
}

#[test]
fn public_owned_string_local_names_keep_their_meanings() {
    let run = run_directory("local");
    let local = "pub struct String { block: i64, len: i64, capacity: i64 } pub fn create() -> String { return String { block: 1, len: 2, capacity: 3 }; } pub fn clear(s: &mut String) { s.len = 0; }";
    let source = "import string; fn take(v: &mut i64) { v += 1; } fn main() -> i32 { let mut s = string.create(); s.len = 5; take(&mut s.capacity); string.clear(&mut s); let string.String { block: b, len: n, capacity: c } = s; return if b == 1 && n == 0 && c == 4 { 0 } else { 1 }; }";
    for profile in PROFILES {
        compile_both(
            &run.join(format!("local-{profile:?}")),
            source,
            &[("string.cyt", local)],
            profile,
        );
        let names = "import string; struct String { len: i64, capacity: i64 } fn clear(n: &mut i64) { n += 1; } fn cytlus_string_view() -> i64 { return 2; } fn main() -> i32 { let mut s = String { len: 1, capacity: 2 }; clear(&mut s.len); return if s.len == cytlus_string_view() { 0 } else { 1 }; }";
        compile_both(&run.join(format!("names-{profile:?}")), names, &[], profile);
    }
    // A directory with the exact name is inspectable but unreadable as a source file.
    for profile in PROFILES {
        let case = run.join(format!("read-failure-{profile:?}"));
        std::fs::create_dir_all(case.join("string.cyt")).unwrap();
        std::fs::write(case.join("main.cyt"), "import string; fn main() {}").unwrap();
        let output = cli(&case, profile, true);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let message = String::from_utf8(output.stderr).unwrap();
        assert!(
            message.contains("could not read module file `string.cyt`"),
            "{message}"
        );
        assert!(!case.join("out.h").exists());
    }
}

#[test]
fn public_owned_string_heap_stays_hosted_only() {
    let run = run_directory("heap-rejection");
    let source = "import string; import alloc; fn main() { let mut a = alloc.heap(); string.create(&mut a, 0); }";
    let at = source.find("heap").unwrap();
    reject_both(
        &run,
        source,
        &[Diagnostic::new(
            "`alloc.heap` is not available in freestanding output",
            Span::new(at, at + 4),
        )],
        TargetProfile::Freestanding,
    );
}
