use super::*;
use crate::cnames::{CNames, CTempType};
use crate::modules::{InMemoryModuleSource, LoadedProgram};
use crate::reachability::KeepSet;
use crate::test_c_runner::run_c;
use crate::types::{BodyId, BodyOwner, CallTarget};
use crate::validated::ValidatedProgram;

fn load(
    source: &str,
    modules: &[(&str, &str)],
) -> (
    LoadedProgram,
    (
        crate::checked_operations::CheckedOperations,
        crate::io_format::SharedFormats,
    ),
) {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    for &(file, text) in modules {
        sources.add_file(file, text);
    }
    let (mut loaded, std) = crate::modules::load_for_compilation("main.cyt", &sources).unwrap();
    let checked = crate::synthesize_helpers(&mut loaded, std.unwrap());
    (loaded, checked)
}

fn validate(
    loaded: &LoadedProgram,
    (checked, formats): (
        crate::checked_operations::CheckedOperations,
        crate::io_format::SharedFormats,
    ),
) -> ValidatedProgram<'_> {
    crate::validated::analyze_program_with_sources(
        &loaded.program,
        Some(checked),
        None,
        Some(&loaded.sources),
        Some(&formats),
    )
    .unwrap()
}

#[test]
fn concrete_iterator_children_keep_only_the_selected_member_and_own_their_names() {
    let support = "import std;
        pub struct Cursor {}
        pub struct Item {}
        impl Cursor {
            pub fn next(c: &mut Self) -> std.Option<Item> { return std.Option::<Item>::None(); }
        }
        pub fn make() -> Cursor { return Cursor {}; }";
    let source = "import left; import right;
        fn scan<T>(arg: T) {
            let f = fn() -> Unit { for _ in left.make() {} };
            f();
        }
        fn main() { scan::<i32>(0); scan::<bool>(false); }";
    let (loaded, checked) = load(source, &[("left.cyt", support), ("right.cyt", support)]);
    let validated = validate(&loaded, checked);
    let keep = KeepSet::compute(&validated);
    let names = CNames::build(&validated);
    let mut retained = None;
    for (id, function) in validated
        .defined_functions()
        .filter(|(_, f)| f.name.value == "next")
    {
        let (file, _) = loaded.sources.locate(function.name.token.span);
        let expected = file.display_path.ends_with("left.cyt");
        assert_eq!(keep.keeps_function(id), expected);
        if expected {
            retained = Some(id);
        }
    }
    let next = retained.unwrap();
    let mut count = 0;
    for (owner, _) in validated
        .defined_functions()
        .filter(|(id, _)| validated.is_instance(*id))
    {
        let parent = BodyId::Function(BodyOwner::Concrete(owner));
        let parent_facts = validated.body_analysis(parent).unwrap();
        let [(_, child)] = parent_facts.children.as_slice() else {
            panic!("{parent_facts:?}")
        };
        let facts = validated.body_analysis(*child).unwrap();
        let site = facts
            .calls
            .iter()
            .find_map(|(site, call)| (*call == CallTarget::Direct(next)).then_some(*site))
            .unwrap();
        assert!(
            !parent_facts
                .calls
                .iter()
                .any(|(_, call)| *call == CallTarget::Direct(next))
        );
        assert!(validated.iterator_foreach_at(parent, site).is_none());
        let plan = validated.iterator_foreach_at(*child, site).unwrap();
        assert!(keep.keeps_body(*child));
        assert!(keep.keeps_type(&plan.result.ty));
        assert!(keep.keeps_type(&plan.payload));
        let allocated = names.closures.body(*child);
        for request in validated.body_evaluation_temp_requests(*child).unwrap() {
            let (_, name) = allocated
                .temp_sites
                .iter()
                .find(|(key, _)| *key == request.key)
                .unwrap();
            let expected = match request.kind {
                EvaluationTempKind::PlacePointer => CTempType::PlacePointer(request.ty.clone()),
                EvaluationTempKind::Value => CTempType::Value(request.ty.clone()),
                kind => panic!("unexpected request {kind:?}"),
            };
            assert!(allocated.temps.contains(&(name.clone(), expected)));
        }
        count += 1;
    }
    assert_eq!(count, 2);
    let c = CodeGenerator::new(&validated).generate();
    let name = names.function_c_name(next);
    assert_eq!(c.matches(&format!(" = {name}(")).count(), 2, "{c}");
    assert!(
        c.lines()
            .any(|line| line.contains(&format!(" {name}(")) && line.ends_with(" {"))
    );
    for body in &names.closures.bodies {
        for (temp, _) in &body.temps {
            assert!(c.matches(temp).count() > 1, "{temp}\n{c}");
        }
    }
}

#[test]
fn iterator_start_checks_each_projection_before_evaluating_the_next() {
    let source = "import std;
        struct Cursor {}
        impl Cursor {
            fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); }
        }
        fn first() -> i32 { return 0; }
        fn later() -> std.Result<i32, i32> { return std.Result::<i32, i32>::Err(42); }
        fn scan(grid: &mut [[Cursor; 2]; 2]) -> std.Result<i32, i32> {
            for _ in grid[first()][later()?] {}
            return std.Result::<i32, i32>::Ok(0);
        }";
    let (loaded, checked) = load(source, &[]);
    let validated = validate(&loaded, checked);
    let (id, scan) = validated
        .defined_functions()
        .find(|(_, f)| f.name.value == "scan")
        .unwrap();
    let crate::ast::Statement::ForEach { header, source, .. } = &scan.body.statements[0] else {
        panic!()
    };
    let crate::ast::ForEachSource::Array { expression } = source.as_ref() else {
        panic!()
    };
    let body = BodyId::Function(BodyOwner::Concrete(id));
    let plan = validated.iterator_foreach_at(body, *header).unwrap();
    let mut codegen = CodeGenerator::new(&validated);
    codegen.current_body = Some(body);
    codegen.emit_iterator_start(plan, expression);
    let start = codegen.output.join("\n");
    let bounds = format!("(void){}(", codegen.names.index_signed().unwrap());
    let tokens = ["first()", bounds.as_str(), "later()"];
    let sites = tokens.map(|token| {
        start
            .find(token)
            .unwrap_or_else(|| panic!("{token}\n{start}"))
    });
    assert!(sites.windows(2).all(|pair| pair[0] < pair[1]), "{start}");
    assert_eq!(start.matches("first()").count(), 1);
    assert_eq!(start.matches("later()").count(), 1);
    assert_eq!(start.matches(&bounds).count(), 2);
    let pointer = codegen.temp_for(plan.address.key);
    assert!(codegen.names.evaluation_temps_in(id).contains(&(
        pointer.to_owned(),
        CTempType::PlacePointer(plan.address.ty.clone())
    )));
    assert_eq!(start.matches(&format!("{pointer} = &")).count(), 1);
    assert_eq!(start.matches("return ").count(), 1);
}

#[test]
fn settled_iterator_introduction_reaches_direct_c_and_returns_42() {
    let (loaded, checked) = load(
        include_str!("../../../tests/iterator_for/introduction.cyt"),
        &[],
    );
    let validated = validate(&loaded, checked);
    let (next, _) = validated
        .defined_functions()
        .find(|(_, f)| f.name.value == "next")
        .unwrap();
    let names = CNames::build(&validated);
    let name = names.function_c_name(next);
    let c = CodeGenerator::new(&validated).generate();
    assert_eq!(c.matches(&format!(" = {name}(")).count(), 1, "{c}");
    assert!(
        c.lines()
            .any(|line| line.contains(&format!(" {name}(")) && line.ends_with(" {"))
    );
    assert!(
        !c.contains("(*cytlus") && !c.contains("cytlus_callable_"),
        "{c}"
    );
    run_c(&c, 42);
}

#[test]
fn iterator_plan_ledger_checks_missing_and_repeated_rendering() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let source = "import std;
        struct Cursor {}
        impl Cursor {
            fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); }
        }
        fn main() {
            let mut c = Cursor {};
            for _ in c {}
        }";
    let (loaded, checked) = load(source, &[]);
    let validated = validate(&loaded, checked);
    let keep = KeepSet::compute(&validated);
    let kind = EvaluationPlanKind::IteratorForEach;
    let (body, site) = validated
        .evaluation_plan_uses()
        .find_map(|(site, used)| (used == kind).then_some(site))
        .unwrap();
    let mut codegen = CodeGenerator::new(&validated);
    let check = || codegen.plan_ledger.assert_kept_rendered(&validated, &keep);
    assert!(catch_unwind(AssertUnwindSafe(check)).is_err());
    codegen.generate();
    assert!(
        catch_unwind(AssertUnwindSafe(|| codegen
            .plan_ledger
            .record(body, site, kind)))
        .is_err()
    );
}
