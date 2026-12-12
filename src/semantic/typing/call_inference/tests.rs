use super::*;
use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::semantic::generic_types::type_declaration_bodies;
use crate::types::{ParameterPassing, ReferenceAccess};

const CALLEE: FunctionId = FunctionId(0);
const U8: ResolvedType = ResolvedType::Int {
    width: IntWidth::W8,
    signed: false,
};
const I32: ResolvedType = ResolvedType::Int {
    width: IntWidth::W32,
    signed: true,
};
const F64: ResolvedType = ResolvedType::Float(FloatWidth::F64);

fn globals(source: &str) -> ResolvedGlobals {
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let (_, inputs, diagnostics, _) =
        type_declaration_bodies(&program, None, &Default::default(), Default::default());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    inputs.globals
}

fn conflict(first: (ResolvedType, usize), second: (ResolvedType, usize)) -> Decision {
    Decision::Conflict {
        first: Binding {
            ty: first.0,
            position: first.1,
        },
        second: Binding {
            ty: second.0,
            position: second.1,
        },
    }
}

#[test]
fn references_bind_the_type_of_the_place_for_both_access_modes() {
    let globals = globals("fn f<T>(x: &T, y: &mut T) {}");
    let params = &globals.signatures[0].params;
    for (param, access) in params
        .iter()
        .zip([ReferenceAccess::Shared, ReferenceAccess::Mutable])
    {
        assert_eq!(param.passing, ParameterPassing::Reference(access));
        let mut inference = Inference::new(CALLEE, &globals);
        assert_eq!(inference.unify(&param.ty, &U8, 1), Outcome::Bound);
        assert_eq!(inference.decide(), [Decision::Inferred(U8)]);
    }
}

#[test]
fn different_array_lengths_still_bind_the_element() {
    let globals = globals("fn f<T>(x: [T; 2]) {} fn g(y: [u8; 3]) {}");
    let mut inference = Inference::new(CALLEE, &globals);
    let parameter = &globals.signatures[0].params[0].ty;
    let argument = &globals.signatures[1].params[0].ty;
    assert_eq!(inference.unify(parameter, argument, 1), Outcome::Bound);
    assert_eq!(inference.decide(), [Decision::Inferred(U8)]);
}

#[test]
fn named_instances_bind_by_declaration_and_argument_order() {
    let globals = globals(
        "struct Box<A> { value: A } enum Option<A> { None, Some(A) }
         struct Pair<A, B> { left: A, right: B }
         fn f<T, U>(x: Pair<Box<U>, Option<T>>, y: T) {}
         fn g(x: Pair<Box<bool>, Option<u8>>) {}",
    );
    let params = &globals.signatures[0].params;
    let mut inference = Inference::new(CALLEE, &globals);
    let argument = &globals.signatures[1].params[0].ty;
    assert_eq!(inference.unify(&params[0].ty, argument, 1), Outcome::Bound);
    assert_eq!(
        inference.literal(&params[1].ty, Literal::Integer, 2),
        Outcome::Literal
    );
    assert_eq!(
        inference.decide(),
        [
            Decision::Inferred(U8),
            Decision::Inferred(ResolvedType::Bool)
        ]
    );
}

#[test]
fn similarly_shaped_instances_of_other_declarations_do_not_bind() {
    let globals = globals(
        "struct Box<A> { value: A } struct Other<A> { value: A }
         enum Option<A> { None, Some(A) }
         fn f<T>(x: Box<T>) {} fn g(x: Other<u8>, y: Option<u8>) {}",
    );
    let parameter = &globals.signatures[0].params[0].ty;
    let mut inference = Inference::new(CALLEE, &globals);
    for argument in &globals.signatures[1].params {
        assert_eq!(
            inference.unify(parameter, &argument.ty, 1),
            Outcome::ShapeMismatch
        );
    }
    assert_eq!(inference.decide(), [Decision::Undetermined]);
}

#[test]
fn repeated_parameter_can_conflict_within_one_argument() {
    let globals = globals(
        "struct Pair<A, B> { left: A, right: B }
         fn f<T>(x: Pair<T, T>) {} fn g(x: Pair<u8, bool>) {}",
    );
    let mut inference = Inference::new(CALLEE, &globals);
    let parameter = &globals.signatures[0].params[0].ty;
    let argument = &globals.signatures[1].params[0].ty;
    assert_eq!(inference.unify(parameter, argument, 1), Outcome::Bound);
    assert_eq!(
        inference.decide(),
        [conflict((U8, 1), (ResolvedType::Bool, 1))]
    );
}

#[test]
fn conflict_keeps_the_first_binding_and_first_disagreement() {
    let globals = globals("fn f<T>(a: T, b: T, c: T, d: T) {}");
    let mut inference = Inference::new(CALLEE, &globals);
    let parameter = &globals.signatures[0].params[0].ty;
    for (i, ty) in [I32, I32, U8, F64].iter().enumerate() {
        assert_eq!(inference.unify(parameter, ty, i + 1), Outcome::Bound);
    }
    assert_eq!(inference.decide(), [conflict((I32, 1), (U8, 3))]);
}

#[test]
fn fixed_part_mismatch_discards_the_whole_argument() {
    let globals = globals(
        "struct Pair<A, B> { left: A, right: B }
         fn f<T>(x: Pair<T, i32>, y: T) {} fn g(x: Pair<u8, bool>) {}",
    );
    let params = &globals.signatures[0].params;
    let argument = &globals.signatures[1].params[0].ty;
    let mut inference = Inference::new(CALLEE, &globals);
    assert_eq!(
        inference.unify(&params[0].ty, argument, 1),
        Outcome::ShapeMismatch
    );
    assert_eq!(
        inference.literal(&params[1].ty, Literal::Integer, 2),
        Outcome::Literal
    );
    assert_eq!(inference.decide(), [Decision::Inferred(I32)]);
}

#[test]
fn a_fixed_array_part_must_match_without_disturbing_prior_bindings() {
    let globals = globals(
        "struct Pair<A, B> { left: A, right: B }
         fn f<T>(x: Pair<T, [i32; 2]>, y: Pair<T, [i32; 2]>) {}
         fn g(x: Pair<u8, [i32; 2]>, y: Pair<bool, [i32; 3]>) {}",
    );
    let params = &globals.signatures[0].params;
    let args = &globals.signatures[1].params;
    let mut inference = Inference::new(CALLEE, &globals);
    assert_eq!(
        inference.unify(&params[0].ty, &args[0].ty, 1),
        Outcome::Bound
    );
    assert_eq!(
        inference.unify(&params[1].ty, &args[1].ty, 2),
        Outcome::ShapeMismatch
    );
    assert_eq!(inference.decide(), [Decision::Inferred(U8)]);
}

#[test]
fn literals_only_bind_bare_callee_parameters() {
    let globals = globals(
        "enum Option<A> { None, Some(A) }
         fn f<T>(x: Option<T>) {} fn g<T>(x: T) {}",
    );
    let mut inference = Inference::new(CALLEE, &globals);
    for signature in &globals.signatures {
        assert_eq!(
            inference.literal(&signature.params[0].ty, Literal::Integer, 1),
            Outcome::ShapeMismatch
        );
    }
    assert_eq!(inference.decide(), [Decision::Undetermined]);
}

#[test]
fn literal_defaults_and_conflicts_follow_occurrence_order() {
    use Literal::{Float, Integer};
    let globals = globals("fn f<T>(x: T, y: T) {}");
    let parameter = &globals.signatures[0].params[0].ty;
    for (a, b, expected) in [
        (Integer, Integer, Decision::Inferred(I32)),
        (Float, Float, Decision::Inferred(F64)),
        (Integer, Float, conflict((I32, 1), (F64, 2))),
        (Float, Integer, conflict((F64, 1), (I32, 2))),
    ] {
        let mut inference = Inference::new(CALLEE, &globals);
        assert_eq!(inference.literal(parameter, a, 1), Outcome::Literal);
        assert_eq!(inference.literal(parameter, b, 2), Outcome::Literal);
        assert_eq!(inference.decide(), [expected]);
    }
}

#[test]
fn known_type_overrides_even_mixed_literals() {
    let globals = globals("fn f<T>(a: T, b: T, c: T) {}");
    let parameter = &globals.signatures[0].params[0].ty;
    let mut inference = Inference::new(CALLEE, &globals);
    inference.literal(parameter, Literal::Integer, 1);
    inference.literal(parameter, Literal::Float, 2);
    inference.unify(parameter, &U8, 3);
    assert_eq!(inference.decide(), [Decision::Inferred(U8)]);
}

#[test]
fn caller_parameter_is_a_known_type_even_in_a_recursive_call() {
    let globals = globals("fn first<T>(x: T, y: T) {} fn outer<T>(x: T) {}");
    let parameter = &globals.signatures[0].params[0].ty;
    for signature in &globals.signatures {
        let argument = &signature.params[0].ty;
        let mut inference = Inference::new(CALLEE, &globals);
        assert_eq!(inference.unify(parameter, argument, 1), Outcome::Bound);
        inference.literal(parameter, Literal::Integer, 2);
        assert_eq!(inference.decide(), [Decision::Inferred(argument.clone())]);
    }
}
