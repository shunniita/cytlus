use super::*;
use crate::modules::{InMemoryModuleSource, LoadedProgram};
use crate::{lexer::Lexer, parser::Parser};

fn parse(source: &str) -> Program {
    let mut parser = Parser::new(Lexer::new(source.to_owned()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    program
}

fn load(
    root: &str,
    modules: &[(&str, &str)],
) -> (
    LoadedProgram,
    Option<CheckedOperations>,
    Option<crate::io_format::SharedFormats>,
) {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", root);
    for &(file, source) in modules {
        sources.add_file(file, source);
    }
    let (mut loaded, std) = crate::modules::load_for_compilation("main.cyt", &sources).unwrap();
    let (checked, formats) = std
        .map(|std| crate::synthesize_helpers(&mut loaded, std))
        .unzip();
    (loaded, checked, formats)
}

fn check(root: &str, modules: &[(&str, &str)]) -> (AnalyzedBodies, Vec<Diagnostic>) {
    let (loaded, checked, formats) = load(root, modules);
    check_declarations(
        &loaded.program,
        checked,
        &loaded.sources,
        &HashSet::new(),
        formats.as_ref(),
    )
}

pub(in crate::semantic) fn check_worklist(
    source: &str,
) -> (
    LoadedProgram,
    AnalyzedBodies,
    Vec<Diagnostic>,
    generic_types::InstanceAnalysis,
) {
    let (loaded, checked, formats) = load(source, &[]);
    let preparation = const_eval::prepare(&loaded.program);
    assert!(
        preparation.diagnostics.is_empty(),
        "{:?}",
        preparation.diagnostics
    );
    let steps = HashSet::new();
    let checking = Checking::new(Some(&loaded.sources), Some(&steps), formats.as_ref());
    let (bodies, diagnostics, signatures) = generic_types::check_declaration_bodies(
        &loaded.program,
        checked,
        &preparation.facts,
        checking,
    );
    let locate = |span| crate::diagnostic::source_position(source, "main.cyt", span);
    let instances = generic_types::check_instances_with_context(
        &loaded.program,
        BodyCheckContext {
            checked_operations: checked,
            instance_typing: None,
            iterator_check: checking,
        },
        &bodies,
        &diagnostics,
        &signatures,
        Some(&locate),
        &preparation.facts,
    );
    (loaded, bodies, diagnostics, instances)
}

#[test]
fn implicit_next_participates_in_generic_reentry() {
    for (argument, rejected) in [("i64", true), ("i32", false)] {
        let source = format!(
            "import std;
struct Cursor {{}}
fn make() -> Cursor {{ return Cursor {{}}; }}
impl Cursor {{ fn next(c: &mut Self) -> std.Option<i32> {{
    scan::<{argument}>(); return std.Option::<i32>::None();
}} }}
fn scan<T>() {{ for _ in make() {{}} }}
fn main() {{ scan::<i32>(); }}"
        );
        let (_, _, declared_errors, instances) = check_worklist(&source);
        assert!(declared_errors.is_empty(), "{declared_errors:?}");
        let diagnostics = instances.diagnostics;
        if rejected {
            single_error(
                &source,
                &diagnostics,
                "generic function re-entry with different type arguments: \
                 scan::<i32> (requested at main.cyt:8:13) --[for-each header at main.cyt:7:16] -> \
                 Cursor.next --[main.cyt:5:5] -> scan::<i64>",
                "scan::<i64>()",
            );
        } else {
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
        }
    }
}

#[test]
fn concrete_literals_retain_the_declaration_target_in_each_instance() {
    use crate::types::BodyOwner;

    let source = format!(
        "{CURSOR}
        fn scan<T>(value: T) -> T {{
            for _ in make() {{}}
            let visit = fn() -> i32 {{
                for value in make() {{ let payload: i32 = value; }}
                return 0;
            }};
            visit();
            return value;
        }}
        fn main() {{ scan::<i32>(0); scan::<bool>(true); }}"
    );
    let (loaded, declared, errors, instances) = check_worklist(&source);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(
        instances.diagnostics.is_empty(),
        "{:?}",
        instances.diagnostics
    );
    let scan = FunctionId(
        loaded
            .program
            .functions
            .iter()
            .position(|f| f.name.value == "scan")
            .unwrap(),
    );
    let root = BodyId::Function(BodyOwner::Declaration(scan));
    let &[(site, child)] = declared
        .body_analyses
        .get(root)
        .unwrap()
        .children
        .as_slice()
    else {
        panic!("the scan declaration must have one literal");
    };
    let header = &declared.body_analyses.typed_literals[&child]
        .results
        .iterator_headers
        .resolved;
    assert_eq!(header.len(), 1);
    let (&header_site, header) = header.iter().next().unwrap();
    let next = header.selected.next.function;
    assert_eq!(loaded.program.functions[next.0].name.value, "next");
    let root_site = source.find("for _ in make()").unwrap();
    let root_site = Span::new(root_site, root_site + "for _ in make()".len());
    let declared_choice = &declared.body_analyses.iterator_selections[&(root, root_site)];
    assert_eq!(declared_choice.next, Some(next));
    let mut concrete_owners = HashSet::new();
    for (&body, literal) in &instances.body_analyses.typed_literals {
        let BodyId::Literal {
            owner: owner @ BodyOwner::Concrete(_),
            site: concrete_site,
        } = body
        else {
            continue;
        };
        assert_eq!(concrete_site, site);
        let parent = BodyId::Function(owner);
        assert_eq!(
            &instances.body_analyses.iterator_selections[&(parent, root_site)],
            declared_choice
        );
        let facts = instances.body_analyses.get(body).unwrap();
        assert_eq!(facts.parent, Some(parent));
        assert_eq!(
            instances.body_analyses.get(parent).unwrap().children,
            [(site, body)]
        );
        assert!(facts.signature.is_some());
        assert!(concrete_owners.insert(owner));
        let resolved = &literal.results.iterator_headers.resolved[&header_site];
        assert_eq!(resolved.body, body);
        assert_eq!(resolved.selected.next.function, next);
        assert_eq!(resolved.selected.next.payload, header.selected.next.payload);
        assert_eq!(resolved.pattern, header.pattern);
    }
    assert_eq!(concrete_owners.len(), 2);
}

#[test]
fn concrete_receiver_cannot_make_an_opaque_declaration_eligible() {
    use crate::types::BodyOwner;

    let source = format!(
        "{CURSOR}
        fn scan<T>(input: T) {{ let mut cursor = input; for _ in cursor {{}} }}
        fn main() {{ scan::<Cursor>(make()); }}"
    );
    let (_, declared, errors, instances) = check_worklist(&source);
    single_error(
        &source,
        &errors,
        "for-each requires a fixed-length array or an integer range",
        "cursor",
    );
    assert!(
        instances.diagnostics.is_empty(),
        "{:?}",
        instances.diagnostics
    );
    let choices = &declared.body_analyses.iterator_selections;
    assert_eq!(choices.len(), 1);
    let (&(body, header), choice) = choices.iter().next().unwrap();
    assert!(matches!(body, BodyId::Function(BodyOwner::Declaration(_))));
    assert!(matches!(
        choice.source,
        SourceClassification::Ineligible(ResolvedType::OpaqueParameter { .. })
    ));
    assert_eq!(choice.next, None);
    assert_eq!(instances.body_analyses.iterator_selections.len(), 1);
    let (&(concrete, concrete_header), concrete_choice) = instances
        .body_analyses
        .iterator_selections
        .iter()
        .next()
        .unwrap();
    assert!(matches!(concrete, BodyId::Function(BodyOwner::Concrete(_))));
    assert_eq!(concrete_header, header);
    assert_eq!(concrete_choice, choice);
    let receiver = Span::new(header.end - "cursor".len(), header.end);
    assert!(
        instances
            .body_analyses
            .get(concrete)
            .unwrap()
            .expression_types
            .iter()
            .any(|(site, ty)| *site == receiver && matches!(ty, ResolvedType::Struct(_)))
    );
}

#[test]
fn only_valid_headers_contribute_calls_in_each_body() {
    use crate::types::BodyOwner;

    let source = "import domain; fn scan<T>(opaque: T) {
        let mut moved = domain.cursor();
        domain.consume_cursor(moved);
        for _ in moved {}
        let mut back = domain.cursor();
        for _ in back { defer domain.consume_cursor(back); continue; }
        let mut row: [domain.Cursor; 1] = [domain.cursor()];
        for _ in row[index(&mut row)] {}
        let fixed = domain.cursor();
        for _ in fixed {}
        for _ in missing {}
        for _ in domain.number(true) {}
        for _ in domain.incomplete() {}
        for _ in opaque {}
        for true in domain.flags() {}
        let mut consumed = domain.cursor();
        for true in domain.consume_flags(consumed) {}
        for _ in consumed {}
        for (item, _) in domain.rows() step 1 {}
        for item in domain.cursor() { defer undefined_cleanup(); }
        let f = fn() -> i32 {
            let mut inner = domain.cursor();
            domain.consume_cursor(inner);
            for _ in inner {}
            for _ in undefined {}
            for item in domain.flags() {}
            return 0;
        };
    }
    fn index(row: &mut [domain.Cursor; 1]) -> i32 { return 0; }";
    let domain = format!(
        "{} pub fn consume_flags(c: Cursor) -> Flags {{ return Flags {{}}; }}",
        PATTERNS_DOMAIN.replace("pub struct Cursor", "#[move] pub struct Cursor")
    );
    let (bodies, _) = check_provisional(source, &domain);
    let mut calls: Vec<_> = bodies
        .body_analyses
        .iterator_calls
        .iter()
        .flat_map(|(&body, calls)| calls.iter().map(move |&(site, _)| (site, body)))
        .collect();
    calls.sort_by_key(|(site, _)| site.start);
    let [(outer_site, outer), (inner_site, inner)] = calls.as_slice() else {
        panic!("expected the two valid header calls, got {calls:?}");
    };
    assert_eq!(
        &source[outer_site.start..outer_site.end],
        "for item in domain.cursor()"
    );
    assert_eq!(
        &source[inner_site.start..inner_site.end],
        "for item in domain.flags()"
    );
    assert!(matches!(outer, BodyId::Function(BodyOwner::Declaration(_))));
    assert!(matches!(inner, BodyId::Literal { .. }));
    assert_eq!(
        bodies.body_analyses.get(*inner).unwrap().parent,
        Some(*outer)
    );
}

fn single_error(source: &str, diagnostics: &[Diagnostic], message: &str, highlighted: &str) {
    let [diagnostic] = diagnostics else {
        panic!("expected one diagnostic, got {diagnostics:?}");
    };
    assert_eq!(diagnostic.diagnostic.message, message);
    assert_eq!(
        &source[diagnostic.span.start..diagnostic.span.end],
        highlighted
    );
}

#[test]
fn declaration_typing_classifies_visited_non_range_sources() {
    use SourceClassification::{Eligible, Ineligible, Unresolved};

    let source = "
        const N: i32 = 2;
        struct Cursor { n: i32 }
        enum State { Ready(i32), Done }
        struct Box<T> { value: T }
        fn check<T>(
            state: State, shared: &Cursor, exclusive: &mut Cursor,
            boxed: Box<i32>, generic: T, slice: &[i32]
        ) {
            let cur = Cursor { n: 0 };
            let array: [i32; N] = [1, 2];
            for cur in cur {}
            for item in state {}
            for item in shared {}
            for item in exclusive {}
            for item in boxed {}
            for item in generic {}
            for item in slice {}
            for item in missing {}
            for item in array {}
            for item in 0..N {}
        }";
    let (bodies, diagnostics) = check(source, &[]);
    let mut sources: Vec<_> = bodies
        .body_analyses
        .iterator_selections
        .into_iter()
        .map(|((_, header), choice)| (header, choice.source))
        .collect();
    sources.sort_by_key(|(header, _)| header.start);
    assert_eq!(sources.len(), 9, "{sources:?}");
    let classifications: Vec<_> = sources.into_iter().map(|(_, kind)| kind).collect();
    let [
        Eligible(ResolvedType::Struct(cursor)),
        Eligible(ResolvedType::Enum(_)),
        Eligible(ResolvedType::Struct(shared)),
        Eligible(ResolvedType::Struct(exclusive)),
        Ineligible(ResolvedType::Struct(boxed)),
        Ineligible(ResolvedType::OpaqueParameter { .. }),
        Ineligible(ResolvedType::Slice { .. }),
        Unresolved,
        Ineligible(ResolvedType::Array { length: 2, .. }),
    ] = classifications.as_slice()
    else {
        panic!("{classifications:?}");
    };
    assert_eq!(cursor, shared);
    assert_eq!(cursor, exclusive);
    assert_ne!(cursor, boxed);
    let diagnosed: Vec<_> = diagnostics
        .iter()
        .map(|d| &source[d.span.start..d.span.end])
        .collect();
    assert_eq!(
        diagnosed,
        [
            "cur",
            "state",
            "shared",
            "exclusive",
            "boxed",
            "generic",
            "slice",
            "missing"
        ],
        "{diagnostics:?}"
    );
}

#[test]
fn only_type_impl_members_supply_next() {
    let source = "
        struct Cursor { next: i32 }
        fn next(c: &mut Cursor) -> i32 { return c.next; }
        trait Step { fn next(c: &mut Self) -> i32; }
        impl Step for Cursor { fn next(c: &mut Self) -> i32 { return c.next; } }
        fn scan(cursor: &mut Cursor) { for _ in cursor {} }";
    let (bodies, diagnostics) = check(source, &[]);
    assert!(bodies.iterator_headers.resolved.is_empty());
    single_error(
        source,
        &diagnostics,
        "`Cursor` has no type function `next`",
        "cursor",
    );
}

#[test]
fn next_signature_errors_precede_later_checks() {
    let cases = [
        (
            "",
            "0",
            "iterator `next` must take exactly one `&mut Self` parameter",
        ),
        (
            "c: &Cursor",
            "c.n",
            "iterator `next` must take exactly one `&mut Self` parameter",
        ),
        (
            "c: &mut Self, extra: i32",
            "c.n + extra",
            "iterator `next` must take exactly one `&mut Self` parameter",
        ),
        (
            "c: &mut Self",
            "c.n",
            "iterator `next` must return bundled `std.Option<T>`, found `i32`",
        ),
    ];
    for (parameters, value, message) in cases {
        let source = format!(
            "struct Cursor {{ n: i32 }}
             impl Cursor {{ fn next({parameters}) -> i32 {{ return {value}; }} }}
             fn scan(cursor: &Cursor) {{ for _ in cursor {{}} }}"
        );
        let (bodies, diagnostics) = check(&source, &[]);
        assert!(bodies.iterator_headers.resolved.is_empty());
        single_error(&source, &diagnostics, message, "cursor");
    }
    let source = "import domain; fn scan(cursor: &domain.Cursor) { for _ in cursor {} }";
    let domain = "pub struct Cursor {} impl Cursor { fn next() -> i32 { return 0; } }";
    let (_, diagnostics) = check(source, &[("domain.cyt", domain)]);
    single_error(
        source,
        &diagnostics,
        "function `next` is not public in module `domain`",
        "cursor",
    );
}

#[test]
fn same_named_option_in_local_std_is_rejected_by_origin() {
    let source = "
        import std;
        struct Cursor {}
        impl Cursor {
            fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); }
        }
        fn scan(cursor: &mut Cursor) { for _ in cursor {} }";
    let fake = "pub enum Option<T> { None, Some(T) }";
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    sources.add_file("std.cyt", fake);
    let failure = crate::compile_program("main.cyt", &sources, crate::TargetProfile::Hosted)
        .expect_err("local std.cyt is reserved");
    assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
    assert_eq!(
        failure.diagnostics[0].message,
        "module name `std` is reserved and cannot be defined by local file `std.cyt`"
    );
    let (file, span) = failure.sources.locate(failure.diagnostics[0].span);
    assert_eq!(file.display_path, "main.cyt");
    assert_eq!(&source[span.start..span.end], "std");

    let user_source = "
        import fake_std;
        struct Cursor {}
        impl Cursor {
            fn next(c: &mut Self) -> fake_std.Option<i32> { return fake_std.Option::<i32>::None(); }
        }
        fn scan(cursor: &mut Cursor) { for _ in cursor {} }";
    let (_, diagnostics) = check(user_source, &[("fake_std.cyt", fake)]);
    single_error(
        user_source,
        &diagnostics,
        "iterator `next` must return bundled `std.Option<T>` from `<cytlus:std>`, found `fake_std.Option<i32>` from `fake_std.cyt`",
        "cursor",
    );
}

#[test]
fn public_next_resolves_by_type_and_carries_concrete_option_without_local_import() {
    let left = "
        import std;
        pub struct Cursor {}
        impl Cursor {
            pub fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); }
        }";
    let right = "
        import std;
        pub enum Cursor { Stop }
        impl Cursor {
            pub fn next(c: &mut Cursor) -> std.Option<bool> { return std.Option::<bool>::None(); }
        }";
    let source = "
        import left;
        import right;
        fn scan(a: &mut left.Cursor, b: &mut right.Cursor) {
            for _ in a {}
            for _ in b {}
        }";
    let (loaded, checked, formats) = load(source, &[("left.cyt", left), ("right.cyt", right)]);
    let (bodies, diagnostics) = check_declarations(
        &loaded.program,
        checked,
        &loaded.sources,
        &HashSet::new(),
        formats.as_ref(),
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let mut selected: Vec<_> = bodies.iterator_headers.resolved.into_iter().collect();
    selected.sort_by_key(|(header, _)| header.start);
    let [(_, first), (_, second)] = selected.as_slice() else {
        panic!("{selected:?}");
    };
    let (first, second) = (&first.selected.next, &second.selected.next);
    assert_eq!(first.payload, primitive_type("i32").unwrap());
    assert_eq!(second.payload, ResolvedType::Bool);
    assert_ne!(first.option, second.option);
    assert_ne!(first.function, second.function);
    for (next, from) in [(first, "left.cyt"), (second, "right.cyt")] {
        let function = &loaded.program.functions[next.function.0];
        assert_eq!(function.name.value, "next");
        assert_eq!(
            loaded
                .sources
                .locate(function.name.token.span)
                .0
                .display_path,
            from
        );
        assert_eq!((next.some, next.none), (VariantId(1), VariantId(0)));
    }
    let explicit = format!("{source} fn explicit(result: std.Option<i32>) {{}}");
    let (_, diagnostics) = check(&explicit, &[("left.cyt", left), ("right.cyt", right)]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");

    let unqualified = format!("{source} fn missing(result: Option<i32>) {{}}");
    let (_, diagnostics) = check(&unqualified, &[("left.cyt", left), ("right.cyt", right)]);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(
        diagnostics[0]
            .diagnostic
            .message
            .contains("undefined type name `Option`"),
        "{diagnostics:?}"
    );
}

pub(in crate::semantic) const CURSOR: &str = "
    import std;
    struct Cursor {}
    impl Cursor {
        fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); }
    }
    fn make() -> Cursor { return Cursor {}; }
";

#[test]
fn mutable_places_reborrow_the_selected_storage_and_calls_are_owned() {
    use crate::types::PlaceProjection;

    let source = format!(
        "{CURSOR}
        struct Holder {{ entry: Cursor }}
        fn scan(arg: &mut Cursor) {{
            let mut local = make();
            let mut holder = Holder {{ entry: make() }};
            let mut row: [Cursor; 2] = [make(), make()];
            let index = 0;
            for _ in local {{}}
            for _ in holder.entry {{}}
            for _ in row[index] {{}}
            for _ in arg {{}}
            for _ in make() {{}}
        }}"
    );
    let (bodies, diagnostics) = check(&source, &[]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let mut entries: Vec<_> = bodies.iterator_headers.resolved.into_iter().collect();
    entries.sort_by_key(|(header, _)| header.start);
    assert_eq!(entries.len(), 5);
    for ((_, selected), (root, projections)) in entries.iter().zip([
        ("local", vec![]),
        ("holder", vec![PlaceProjection::Field("entry".into())]),
        ("row", vec![PlaceProjection::Index(None)]),
        ("arg", vec![]),
    ]) {
        let Receiver::Place(reference) = &selected.selected.receiver else {
            panic!("`{root}` must refer to a place");
        };
        let span = reference.path.root_declaration;
        assert_eq!(&source[span.start..span.end], root);
        assert!(span.start < source.find("for _ in").unwrap());
        assert_eq!(reference.path.projections, projections);
        assert_eq!(reference.access, ReferenceAccess::Mutable);
        assert_eq!(reference.ty, selected.selected.receiver_type);
    }
    assert_eq!(entries[4].1.selected.receiver, Receiver::Owned);
}

#[test]
fn immutable_places_and_shared_reference_parameters_use_the_existing_diagnostic() {
    for function in [
        "fn scan() { let cursor = make(); for _ in cursor {} }",
        "fn scan(cursor: &Cursor) { for _ in cursor {} }",
    ] {
        let source = format!("{CURSOR}{function}");
        let (bodies, diagnostics) = check(&source, &[]);
        assert!(bodies.iterator_headers.resolved.is_empty());
        single_error(
            &source,
            &diagnostics,
            "cannot create mutable reference to immutable place `cursor`",
            "cursor",
        );
    }
}

const PATTERNS_DOMAIN: &str = "
    import std;
    pub struct Cursor {}
    pub struct Pairs {}
    pub struct Rows {}
    pub struct Pair { n: i32, flag: bool }
    pub struct Row { inner: Pairs, ordinal: i32 }
    pub struct Flags {}
    pub struct Incomplete {}
    #[move] pub struct Parcel {}
    pub struct Parcels {}
    impl Cursor {
        pub fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); }
    }
    impl Pairs {
        pub fn next(c: &mut Self) -> std.Option<Pair> { return std.Option::<Pair>::None(); }
    }
    impl Rows {
        pub fn next(c: &mut Self) -> std.Option<Row> { return std.Option::<Row>::None(); }
    }
    impl Flags {
        pub fn next(c: &mut Self) -> std.Option<bool> { return std.Option::<bool>::None(); }
    }
    impl Parcels {
        pub fn next(c: &mut Self) -> std.Option<Parcel> { return std.Option::<Parcel>::None(); }
    }
    pub fn cursor() -> Cursor { return Cursor {}; }
    pub fn pairs() -> Pairs { return Pairs {}; }
    pub fn rows() -> Rows { return Rows {}; }
    pub fn flags() -> Flags { return Flags {}; }
    pub fn incomplete() -> Incomplete { return Incomplete {}; }
    pub fn parcels() -> Parcels { return Parcels {}; }
    pub fn number(n: i32) {}
    pub fn consume_cursor(c: Cursor) {}
";

fn check_provisional(root: &str, domain: &str) -> (AnalyzedBodies, Vec<Diagnostic>) {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", root);
    sources.add_file("domain.cyt", domain);
    let pass = crate::modules::load_provisional_iterators(
        "main.cyt",
        &sources,
        &Default::default(),
        crate::TargetProfile::Hosted,
    );
    assert!(pass.diagnostics.is_empty(), "{:?}", pass.diagnostics);
    let step_sites = pass.step_sites();
    let mut loaded = pass.loaded;
    let (checked, formats) = pass
        .bundled_std
        .map(|std| crate::synthesize_helpers(&mut loaded, std))
        .unzip();
    check_declarations(
        &loaded.program,
        checked,
        &loaded.sources,
        &step_sites,
        formats.as_ref(),
    )
}

#[test]
fn payloads_use_owned_let_patterns_scoped_to_the_body() {
    let source = "
        import domain;
        fn scan() {
            let mut cursor = domain.cursor();
            for cursor in cursor { domain.number(cursor); }
            domain.consume_cursor(cursor);
            for domain.Pair { n: n, flag: _ } in domain.pairs() { domain.number(n); }
            for _ in domain.pairs() {}
            for parcel in domain.parcels() {}
        }";
    let (bodies, diagnostics) = check_provisional(source, PATTERNS_DOMAIN);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let mut loops: Vec<_> = bodies.iterator_headers.resolved.into_iter().collect();
    loops.sort_by_key(|(header, _)| header.start);
    let [(_, shadow), (_, pair), (_, wildcard), (_, owned)] = loops.as_slice() else {
        panic!("{loops:?}");
    };
    for (resolved, name) in [(shadow, "cursor"), (pair, "n")] {
        let [binding] = resolved.pattern.bindings.as_slice() else {
            panic!("{resolved:?}");
        };
        let span = binding.declaration;
        assert_eq!(&source[span.start..span.end], name);
        assert_eq!(binding.ty, primitive_type("i32").unwrap());
    }
    let Receiver::Place(receiver) = &shadow.selected.receiver else {
        panic!("the source must resolve to the outer local");
    };
    assert!(receiver.path.root_declaration.start < shadow.pattern.span.start);
    assert!(wildcard.pattern.bindings.is_empty());
    assert_eq!(
        wildcard.pattern.pattern,
        crate::types::ResolvedPattern::Wildcard
    );
    let [binding] = owned.pattern.bindings.as_slice() else {
        panic!("{owned:?}");
    };
    assert!(matches!(binding.ty, ResolvedType::Struct(_)));
    assert_eq!(binding.ty, owned.selected.next.payload);
}

#[test]
fn pattern_binding_remains_immutable() {
    let source = "import domain; fn scan() { for domain.Pair { n: n, flag: _ } in domain.pairs() { n = 1; } }";
    let (_, diagnostics) = check_provisional(source, PATTERNS_DOMAIN);
    single_error(
        source,
        &diagnostics,
        "cannot assign to immutable variable `n`",
        "n",
    );
}

#[test]
fn only_resolved_and_well_typed_patterns_are_checked_for_refutability() {
    let source = "import domain; fn scan() { for true in domain.flags() {} }";
    let (bodies, diagnostics) = check_provisional(source, PATTERNS_DOMAIN);
    assert!(bodies.iterator_headers.resolved.is_empty());
    single_error(
        source,
        &diagnostics,
        "refutable pattern in `let` binding: `false` is not covered",
        "true",
    );

    let source =
        "import domain; fn scan() { for domain.Pair { n: true, flag: _ } in domain.pairs() {} }";
    let (bodies, diagnostics) = check_provisional(source, PATTERNS_DOMAIN);
    assert!(bodies.iterator_headers.resolved.is_empty());
    single_error(
        source,
        &diagnostics,
        "a `bool` literal pattern cannot match `i32`",
        "true",
    );

    let source =
        "import domain; fn scan() { for (x, _) in domain.incomplete() { domain.number(x); } }";
    let (_, diagnostics) = check_provisional(source, PATTERNS_DOMAIN);
    single_error(
        source,
        &diagnostics,
        "`domain.Incomplete` has no type function `next`",
        "domain.incomplete()",
    );

    let source = "import domain; fn scan() { for true in domain.flags() {} }";
    let domain = "
        import std;
        pub struct Flags {}
        impl Flags { pub fn next(c: &mut Self) -> std.Option<Missing> {} }
        pub fn flags() -> Flags { return Flags {}; }";
    let (bodies, diagnostics) = check_provisional(source, domain);
    assert!(bodies.iterator_headers.resolved.is_empty());
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("{diagnostics:?}");
    };
    assert!(diagnostic.diagnostic.message.contains("Missing"));
    let base = source.len() + 1;
    assert_eq!(
        &domain[diagnostic.span.start - base..diagnostic.span.end - base],
        "Missing"
    );
}

#[test]
fn classification_follows_a_provisional_outer_payload_into_an_inner_candidate() {
    let source = "import domain; fn scan() {
        for domain.Row { inner: inner, ordinal: _ } in domain.rows() {
            for domain.Pair { n: n, flag: _ } in inner {}
        }
    }";
    let (bodies, diagnostics) = check_provisional(source, PATTERNS_DOMAIN);
    single_error(
        source,
        &diagnostics,
        "cannot create mutable reference to immutable place `inner`",
        "inner",
    );
    let headers = bodies.iterator_headers;
    assert_eq!(headers.resolved.len(), 1);
    let resolved = headers.resolved.values().next().unwrap();
    let inner = bodies
        .body_analyses
        .iterator_selections
        .iter()
        .find_map(|((_, span), selection)| {
            (&source[span.start..span.end] == "for domain.Pair { n: n, flag: _ } in inner")
                .then_some(&selection.source)
        })
        .unwrap();
    assert_eq!(
        *inner,
        SourceClassification::Eligible(resolved.pattern.bindings[0].ty.clone())
    );
}

#[test]
fn step_candidates_only_type_the_source_before_syntax_is_final() {
    let source = "import domain; fn scan() {
        for (x, _) in domain.incomplete() step invalid_step() {
            for (n, _) in unvisited {}
        }
        for (true, _) in domain.pairs() step another_invalid_step() {}
    }";
    let (bodies, diagnostics) = check_provisional(source, PATTERNS_DOMAIN);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(bodies.iterator_headers.resolved.is_empty());
    assert_eq!(bodies.body_analyses.iterator_selections.len(), 2);
    assert!(
        bodies
            .body_analyses
            .iterator_selections
            .values()
            .all(|selection| matches!(
                selection.source,
                SourceClassification::Eligible(ResolvedType::Struct(_))
            ))
    );
}

#[test]
fn slice_value_diagnostic_is_preserved_alongside_iterator_diagnostics() {
    let source = "struct Cursor {} fn check(s: &[i32], c: Cursor) { for x in s {} for y in c {} }";
    let result = analyze_for_compilation(&parse(source), None).unwrap_err();
    let messages: Vec<_> = result
        .iter()
        .map(|d| (d.message.as_str(), &source[d.span.start..d.span.end]))
        .collect();
    assert_eq!(
        messages,
        [
            ("a slice parameter cannot be used as a value", "s"),
            ("`Cursor` has no type function `next`", "c"),
        ]
    );
}

const MOVE_CURSOR: &str = "
    import std;
    #[move] struct Cursor {}
    #[move] struct Parcel {}
    impl Cursor {
        fn next(c: &mut Self) -> std.Option<Parcel> { return std.Option::<Parcel>::None(); }
    }
    fn make() -> Cursor { return Cursor {}; }
    fn take(c: Cursor) {}
    fn inspect(c: &Cursor) {}
    fn deliver(p: Parcel) {}
    fn transfer(c: Cursor) -> Cursor { return c; }
";

#[test]
fn first_borrow_rejects_a_moved_receiver() {
    let source =
        format!("{MOVE_CURSOR} fn scan() {{ let mut c = make(); take(c); for _ in c {{}} }}");
    let (_, diagnostics) = check(&source, &[]);
    single_error(&source, &diagnostics, "use of moved value", "c");
    assert_eq!(
        diagnostics[0].span.start,
        source.find("in c {").unwrap() + 3
    );
}

#[test]
fn source_projections_check_full_expression_conflicts_and_move_inputs() {
    let source = format!(
        "{CURSOR}
        fn index(row: &mut [Cursor; 1]) -> i32 {{ return 0; }}
        fn scan() {{ let mut row: [Cursor; 1] = [make()]; for _ in row[index(&mut row)] {{}} }}"
    );
    let (_, diagnostics) = check(&source, &[]);
    single_error(
        &source,
        &diagnostics,
        "place overlaps a mutable reference call in the same full expression",
        "row[index(&mut row)]",
    );

    let source = format!(
        "{CURSOR}
        #[move] struct Ticket {{}}
        fn index(t: Ticket) -> i32 {{ return 0; }}
        fn scan() {{
            let ticket = Ticket {{}};
            let mut row: [Cursor; 1] = [make()];
            for _ in row[index(ticket)] {{ continue; }}
            index(ticket);
        }}"
    );
    let (_, diagnostics) = check(&source, &[]);
    single_error(&source, &diagnostics, "use of moved value", "ticket");
    assert_eq!(diagnostics[0].span.start, source.rfind("ticket").unwrap());
}

#[test]
fn payloads_are_fresh_and_places_are_available_between_calls() {
    let source = format!(
        "{MOVE_CURSOR}
        fn scan(c: &mut Cursor) {{
            for parcel in c {{
                inspect(&c);
                deliver(parcel);
                for _ in c {{ break; }}
                inspect(&c);
            }}
            inspect(&c);
        }}
        fn owned() {{
            let c = make();
            for parcel in transfer(c) {{ deliver(parcel); }}
            take(c);
        }}"
    );
    let (_, diagnostics) = check(&source, &[]);
    single_error(&source, &diagnostics, "use of moved value", "c");
    assert_eq!(diagnostics[0].span.start, source.rfind("c);").unwrap());

    let source = format!(
        "{MOVE_CURSOR} fn scan() {{
            let f = fn() -> i32 {{
                for parcel in make() {{ deliver(parcel); deliver(parcel); }}
                return 0;
            }};
        }}"
    );
    let (_, diagnostics) = check(&source, &[]);
    single_error(&source, &diagnostics, "use of moved value", "parcel");
    assert_eq!(diagnostics[0].span.start, source.rfind("parcel").unwrap());
}

#[test]
fn loop_back_edges_borrow_after_cleanup_and_allow_reinitialization() {
    for body in ["defer take(c); continue;", "defer take(c);"] {
        let source =
            format!("{MOVE_CURSOR} fn scan() {{ let mut c = make(); for _ in c {{ {body} }} }}");
        let (_, diagnostics) = check(&source, &[]);
        let header = source.find("in c {").unwrap() + 3;
        let cleanup = source.find("defer take(c)").unwrap() + "defer take(".len();
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| (diagnostic.message.as_str(), diagnostic.span))
                .collect::<Vec<_>>(),
            [header, cleanup].map(|site| ("use of moved value", Span::new(site, site + 1)))
        );
    }

    let source = format!(
        "{MOVE_CURSOR}
        fn scan() {{
            let mut c = make();
            for _ in c {{
                for _ in c {{ continue; }}
                for _ in c {{ take(c); break; }}
                c = make();
                defer {{ take(c); c = make(); }}
                continue;
            }}
            take(c);
        }}"
    );
    let (_, diagnostics) = check(&source, &[]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");

    let source = format!(
        "{MOVE_CURSOR}
        fn scan() {{
            for _ in make() {{
                let mut inner = make();
                for _ in inner {{ take(inner); continue; }}
            }}
        }}"
    );
    let (_, diagnostics) = check(&source, &[]);
    let header = source.find("in inner").unwrap() + 3;
    assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    assert_eq!(
        diagnostics[0].span,
        Span::new(header, header + "inner".len())
    );
    assert_eq!(diagnostics[0].message, "use of moved value");
}

#[test]
fn break_joins_the_none_exit_after_cleanup_without_borrowing_again() {
    let source = format!(
        "{MOVE_CURSOR} fn scan() {{ let mut c = make(); for _ in c {{ take(c); break; }} inspect(&c); }}"
    );
    let (_, diagnostics) = check(&source, &[]);
    single_error(&source, &diagnostics, "use of moved value", "c");
    assert_eq!(diagnostics[0].span.start, source.rfind("c);").unwrap());

    let source = format!(
        "{MOVE_CURSOR}
        fn scan() {{
            let mut c = make();
            for _ in c {{ defer {{ take(c); c = make(); }} break; }}
            take(c);
        }}"
    );
    let (_, diagnostics) = check(&source, &[]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[test]
fn an_initial_none_still_requires_a_return_after_the_loop() {
    for binding in ["value", "_"] {
        let source =
            format!("{CURSOR} fn scan() -> i32 {{ for {binding} in make() {{ return 42; }} }}");
        let (_, diagnostics) = check(&source, &[]);
        single_error(
            &source,
            &diagnostics,
            "`scan` does not return a value on every path",
            "scan",
        );
    }
}

#[test]
fn propagation_in_the_header_and_body_checks_the_same_cleanup_as_return() {
    let setup = format!(
        "{MOVE_CURSOR}
        fn fallible() -> std.Result<Cursor, i32> {{ return std.Result::<Cursor, i32>::Err(1); }}"
    );
    for exit in [
        "for _ in fallible()? {}",
        "for _ in make() { let fresh = fallible()?; }",
        "return std.Result::<i32, i32>::Err(1);",
    ] {
        let source = format!(
            "{setup} fn scan(c: Cursor) -> std.Result<i32, i32> {{
                errdefer inspect(&c);
                errdefer take(c);
                {exit}
                return std.Result::<i32, i32>::Ok(42);
            }}"
        );
        let (_, diagnostics) = check(&source, &[]);
        single_error(
            &source,
            &diagnostics,
            "cannot move a value protected by errdefer",
            "c",
        );
    }

    let source = format!(
        "{setup} fn scan(c: Cursor) -> std.Result<i32, i32> {{
            errdefer take(c);
            for _ in fallible()? {{
                let fresh = fallible()?;
                take(fresh);
            }}
            inspect(&c);
            return std.Result::<i32, i32>::Ok(42);
        }}"
    );
    let (_, diagnostics) = check(&source, &[]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");

    let source = format!(
        "{setup} fn scan(c: Cursor) -> std.Result<i32, i32> {{
            for _ in make() {{ errdefer inspect(&c); }}
            return std.Result::<i32, i32>::Ok(42);
        }}"
    );
    let (_, diagnostics) = check(&source, &[]);
    single_error(
        &source,
        &diagnostics,
        "`errdefer` is only allowed directly in a function body",
        "errdefer",
    );
}
