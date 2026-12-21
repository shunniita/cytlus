use cytlus::{CompileInput, compile};

fn generate(source: &str) -> String {
    compile(CompileInput {
        source_name: "evaluation-order.cyt",
        source,
    })
    .expect("fixture must compile")
}

#[test]
fn all_comparisons_capture_the_left_operand_in_its_original_type() {
    for ty in ["i32", "f32", "f64", "bool"] {
        let operators: &[&str] = if ty == "bool" {
            &["==", "!="]
        } else {
            &["<", "<=", ">", ">=", "==", "!="]
        };
        for op in operators {
            let value = match ty {
                "bool" => "true",
                "f32" | "f64" => "1.0",
                _ => "1",
            };
            let c = generate(&format!(
                "fn left() -> {ty} {{ return {value}; }}
                 fn right() -> {ty} {{ return {value}; }}
                 #[export] fn compare() -> bool {{ return left() {op} right(); }}"
            ));
            assert!(c.contains(&format!("{ty} cytlus_temp0;")), "{c}");
            assert!(
                c.contains(&format!(
                    "return cytlus_temp0 = left(), cytlus_temp0 {op} right();"
                )),
                "{c}"
            );
        }
    }
}

#[test]
fn float_arithmetic_keeps_the_existing_width_specific_helpers() {
    for ty in ["f32", "f64"] {
        for (op, helper) in [("+", "add"), ("-", "sub"), ("*", "mul")] {
            let c = generate(&format!(
                "fn left() -> {ty} {{ return 2.0; }}
                 fn right() -> {ty} {{ return 3.0; }}
                 fn calculate() -> {ty} {{ return left() {op} right(); }}
                 fn main() -> i32 {{ calculate(); return 0; }}"
            ));
            assert!(c.contains(&format!("{ty} cytlus_temp0;")), "{c}");
            assert!(
                c.contains(&format!(
                    "return cytlus_temp0 = left(), cytlus_float_{helper}_{ty}(cytlus_temp0, right());"
                )),
                "{c}"
            );
            let c_type = if ty == "f32" { "float" } else { "double" };
            assert!(c.contains(&format!("volatile {c_type} result")), "{c}");
        }
    }
}

#[test]
fn only_multiple_sensitive_arguments_get_captures() {
    let stable = generate(
        "fn zero() -> i32 { return 1; }
         fn one(x: i32) -> i32 { return x; }
         fn many(a: i32, b: i32, c: i32) -> i32 { return c; }
         #[export] fn run() -> i32 { zero(); one(zero()); return many(1, zero(), 2); }",
    );
    assert!(!stable.contains("cytlus_temp"), "{stable}");
    let ordered = generate(
        "fn first() -> i32 { return 1; }
         fn second() -> i32 { return 2; }
         fn third() -> i32 { return 3; }
         fn many(a: i32, b: i32, c: i32, d: i32) -> i32 { return d; }
         #[export] fn run() -> i32 { return many(first(), 4, second(), third()); }",
    );
    assert!(ordered.contains(
        "return cytlus_temp0 = first(), cytlus_temp1 = second(), many(cytlus_temp0, 4, cytlus_temp1, third());"
    ), "{ordered}");
    assert!(!ordered.contains("cytlus_temp2"), "{ordered}");
}

#[test]
fn captures_stay_inside_initializers_returns_conditions_and_short_circuit_rhs() {
    let c = generate(
        "fn left() -> i32 { return 1; } fn right() -> i32 { return 2; }
         fn pair(a: i32, b: i32) -> i32 { return a; }
         #[export] fn run(flag: bool) -> bool {
             let value = pair(left(), right());
             pair(left(), pair(left(), right()));
             if left() < right() { pair(left(), right()); }
             return flag && (left() < right()) || (flag || (left() == right()));
         }",
    );
    for text in [
        "const i32 value = (cytlus_temp0 = left(), pair(cytlus_temp0, right()));",
        "cytlus_temp0 = left(), pair(cytlus_temp0, (cytlus_temp1 = left(), pair(cytlus_temp1, right())));",
        "if (cytlus_temp0 = left(), cytlus_temp0 < right())",
        "return (flag && (cytlus_temp0 = left(), cytlus_temp0 < right())) || (flag || (cytlus_temp1 = left(), cytlus_temp1 == right()));",
    ] {
        assert!(c.contains(text), "missing {text}:\n{c}");
    }
}

#[test]
fn scalar_struct_and_array_captures_compose_with_call_result_backing() {
    let c = generate(
        "struct Box { value: i32, array: [i32; 2] }
         fn left() -> i32 { return 1; } fn right() -> i32 { return 2; }
         fn make(a: i32, b: i32) -> Box { return Box { value: a, array: [a, b] }; }
         fn array() -> [i32; 2] { return [1, 2]; }
         fn take(a: i32, b: Box, c: [i32; 2], d: [i32; 2]) -> i32 { return a; }
         #[export] fn run() -> i32 { return take(left(), make(left(), right()),
             make(left(), right()).array, array()); }",
    );
    // The argument captures and call-result backing have different names/types.
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    assert!(body.contains("Box cytlus_temp"), "{body}");
    assert!(body.contains("cytlus_array_i32_2 cytlus_temp"), "{body}");
    assert!(body.contains("= (cytlus_temp"), "{body}");
    assert!(!body.contains("make(left(), right())"), "{body}");
    assert!(!body.contains(").array"), "{body}");
    assert_eq!(
        body.matches("left()").count(),
        3,
        "structural guard only: {body}"
    );
    assert_eq!(
        body.matches("right()").count(),
        2,
        "structural guard only: {body}"
    );
}

#[test]
fn connected_place_and_aggregate_roles_emit_their_declarations() {
    let c = generate(
        "struct Pair { a: i32, b: i32 }
         fn value() -> i32 { return 1; }
         fn unused_roles() -> Pair {
             let mut array: [i32; 2] = [1, 2];
             array[value()] = value();
             return Pair { a: value(), b: value() };
         }
         fn main() -> i32 { unused_roles(); return 0; }",
    );
    assert!(c.contains("Pair cytlus_temp1;"), "{c}");
    assert!(c.contains("i32 *cytlus_temp0;"), "{c}");
    assert!(
        c.contains("cytlus_temp0 = &array.cytlus_items[cytlus_index_i64(value(), 2u)], (*cytlus_temp0) = value();"),
        "{c}"
    );
    assert!(!c.contains("i32 cytlus_temp"), "{c}");
}

#[test]
fn used_physical_slot_is_declared_once_even_when_other_roles_share_it() {
    let c = generate(
        // 境界検査を通した添字の退避は u64 なので、同じ型の値と枠を共有させるため u64 で書く
        "fn value() -> u64 { return 1; }
         fn pair(a: u64, b: u64) -> u64 { return a; }
         #[export] fn run() -> u64 {
             let array: [[i32; 2]; 2] = [[0, 0], [0, 0]];
             array[value()][value()];
             pair(value(), value());
             return pair(value(), value());
         }",
    );
    let body = c.split("u64 run(void) {").nth(1).unwrap();
    assert_eq!(body.matches("u64 cytlus_temp0;").count(), 1, "{body}");
    assert!(!body.contains("u64 cytlus_temp1;"), "{body}");
    assert!(
        body.contains("return cytlus_temp0 = value(), pair(cytlus_temp0, value());"),
        "{body}"
    );
}

#[test]
fn generated_temporaries_do_not_shadow_function_or_local_names() {
    let c = generate(
        "fn cytlus_temp0() -> i32 { return 1; }
         fn take(a: i32, b: i32) -> i32 { return a; }
         #[export] fn run() -> i32 { let cytlus_temp1 = 2; return take(cytlus_temp0(), cytlus_temp0()); }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    assert!(body.contains("i32 cytlus_temp0_0;"), "{body}");
    assert!(
        body.contains(
            "return cytlus_temp0_0 = cytlus_temp0(), take(cytlus_temp0_0, cytlus_temp0());"
        ),
        "{body}"
    );
}

#[test]
fn aggregate_fields_use_source_order_and_preserve_const_initialization() {
    let c = generate(
        "struct Pair { a: i32, b: i32 }
         fn first() -> i32 { return 2; } fn second() -> i32 { return 3; }
         fn run() -> Pair { let value = Pair { b: first(), a: second() }; return value; }
         fn main() -> i32 { run(); return 0; }",
    );
    assert!(c.contains("Pair cytlus_temp0;"), "{c}");
    assert!(
        c.contains(
            "const Pair value = (cytlus_temp0.b = first(), cytlus_temp0.a = second(), cytlus_temp0);"
        ),
        "{c}"
    );
}

#[test]
fn nested_ordered_arrays_build_once_then_copy_complete_wrapper_values() {
    let c = generate(
        "fn first() -> i32 { return 2; } fn second() -> i32 { return 3; }
         fn run() -> [[i32; 2]; 2] { return [[first(), second()], [second(), first()]]; }
         fn main() -> i32 { run(); return 0; }",
    );
    let body = c.split("cytlus_array_i32_2x2 run(void) {").nth(1).unwrap();
    assert_eq!(
        body.matches("cytlus_array_i32_2x2 cytlus_temp").count(),
        1,
        "{body}"
    );
    assert_eq!(
        body.matches("cytlus_array_i32_2 cytlus_temp").count(),
        2,
        "{body}"
    );
    assert!(body.contains(".cytlus_items[0] = ("), "{body}");
    assert!(body.contains(".cytlus_items[1] = ("), "{body}");
    assert!(!body.contains(".cytlus_items[0].cytlus_items"), "{body}");
    assert_eq!(body.matches("first()").count(), 2, "{body}");
    assert_eq!(body.matches("second()").count(), 2, "{body}");
}

#[test]
fn literal_root_projection_keeps_named_backing_through_empty_index_capture_plans() {
    let c = generate(
        "struct Box { first: i32, values: [i32; 2] }
         fn first() -> i32 { return 2; } fn second() -> i32 { return 3; }
         fn index() -> i32 { return 0; }
         #[export] fn run() -> i32 { return Box { values: [first(), second()], first: first() }.values[index()]; }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    assert!(!body.contains(").values"), "{body}");
    assert!(!body.contains("}.values"), "{body}");
    assert!(
        body.contains(".values.cytlus_items[cytlus_index_i64(index(), 2u)];"),
        "{body}"
    );
    assert_eq!(body.matches("first()").count(), 2, "{body}");
    assert_eq!(body.matches("second()").count(), 1, "{body}");
    assert_eq!(body.matches("index()").count(), 1, "{body}");
}

#[test]
fn aggregate_construction_finishes_before_self_copy_destination_changes() {
    let c = generate(
        "struct Pair { a: i32, b: i32 }
         fn id(value: i32) -> i32 { return value; }
         #[export] fn run() -> i32 {
             let mut pair = Pair { a: 2, b: 3 };
             pair = Pair { b: id(pair.a), a: id(pair.b) };
             let mut array: [i32; 2] = [2, 3]; array = [id(array[1]), id(array[0])];
             return pair.a + array[0];
         }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    assert!(
        body.contains(
            "pair = (cytlus_temp2.b = id(pair.a), cytlus_temp2.a = id(pair.b), cytlus_temp2);"
        ),
        "{body}"
    );
    assert!(!body.contains("pair.b = id"), "{body}");
    assert!(body.contains(", array = cytlus_temp"), "{body}");
}

#[test]
fn ordered_array_initializers_keep_const_and_legacy_literals_reuse_one_slot() {
    let c = generate(
        "fn first() -> i32 { return 2; } fn second() -> i32 { return 3; }
         #[export] fn initialize() -> i32 {
             let value: [i32; 2] = [first(), second()]; return value[0];
         }
         fn run() -> [i32; 2] {
             let mut array: [i32; 2] = [1, 2];
             array = [first(), second()]; return [first(), second()];
         }
         fn main() -> i32 { run(); return 0; }",
    );
    assert!(c.contains("const cytlus_array_i32_2 value = (cytlus_temp1.cytlus_items[0] = first(), cytlus_temp1.cytlus_items[1] = second(), cytlus_temp1);"), "{c}");
    let body = c.split("cytlus_array_i32_2 run(void) {").nth(1).unwrap();
    assert_eq!(
        body.matches("cytlus_array_i32_2 cytlus_temp").count(),
        1,
        "{body}"
    );
    assert!(
        body.contains("cytlus_temp0.cytlus_items[1] = second(), array = cytlus_temp0;"),
        "{body}"
    );
    assert!(body.contains("return cytlus_temp0.cytlus_items[0] = first(), cytlus_temp0.cytlus_items[1] = second(), cytlus_temp0;"), "{body}");
}

#[test]
fn ordered_aggregate_and_operand_roles_reuse_a_declared_physical_slot() {
    let c = generate(
        "struct Pair { a: i32, b: i32 }
         fn value() -> i32 { return 1; }
         fn make() -> Pair { return Pair { a: 1, b: 2 }; }
         fn take(a: Pair, b: Pair) -> i32 { return a.a; }
         #[export] fn run() -> i32 {
             let pair = Pair { b: value(), a: value() };
             return take(make(), make());
         }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    assert_eq!(body.matches("Pair cytlus_temp0;").count(), 1, "{body}");
    assert!(!body.contains("cytlus_temp1"), "{body}");
    assert!(
        body.contains(
            "const Pair pair = (cytlus_temp0.b = value(), cytlus_temp0.a = value(), cytlus_temp0);"
        ),
        "{body}"
    );
    assert!(
        body.contains("return cytlus_temp0 = make(), take(cytlus_temp0, make());"),
        "{body}"
    );
}

#[test]
fn read_access_captures_only_needed_indices_without_copying_binding_storage() {
    let c = generate(
        "fn first() -> i32 { return 0; } fn second() -> i32 { return 1; }
         #[export] fn run() -> i32 {
             let grid: [[i32; 2]; 2] = [[2, 3], [4, 5]];
             return grid[first()][second()];
         }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    assert!(body.contains("u64 cytlus_temp0;"), "{body}");
    assert!(
        body.contains(
            "return cytlus_temp0 = cytlus_index_i64(first(), 2u), grid.cytlus_items[cytlus_temp0].cytlus_items[cytlus_index_i64(second(), 2u)];"
        ),
        "{body}"
    );
    assert!(!body.contains("*cytlus_temp"), "{body}");
    assert!(!body.contains("= grid"), "{body}");
    assert_eq!(body.matches("first()").count(), 1, "{body}");
    assert_eq!(body.matches("second()").count(), 1, "{body}");
}

#[test]
fn read_access_keeps_call_backing_and_nested_index_plans_distinct() {
    let c = generate(
        "struct Box { grid: [[i32; 2]; 2], scalar: i32 }
         fn first() -> i32 { return 0; } fn second() -> i32 { return 1; }
         fn make(a: i32, b: i32) -> Box { return Box { grid: [[0, 1], [1, 0]], scalar: a }; }
         #[export] fn run() -> i32 { return make(first(), second()).grid[
             make(first(), second()).grid[first()][second()]][second()]; }
         fn member() -> i32 { return make(first(), second()).scalar; }
         fn main() -> i32 { member(); return 0; }",
    );
    let body = c
        .split("i32 run(void) {")
        .nth(1)
        .unwrap()
        .split("\n}\n")
        .next()
        .unwrap();
    assert!(!body.contains(").grid"), "{body}");
    assert!(body.contains(".grid.cytlus_items[cytlus_temp"), "{body}");
    assert_eq!(body.matches("make(").count(), 2, "{body}");
    assert_eq!(body.matches("first()").count(), 3, "{body}");
    assert_eq!(body.matches("second()").count(), 4, "{body}");
    assert_eq!(body.matches("Box cytlus_temp").count(), 2, "{body}");
    assert!(!c.contains(").scalar"), "{c}");
}

#[test]
fn read_access_keeps_literal_construction_before_multidimensional_projection() {
    let c = generate(
        "struct Row { values: [i32; 2] } struct Box { rows: [Row; 2] }
         fn first() -> i32 { return 0; } fn second() -> i32 { return 1; }
         #[export] fn run() -> i32 { return Box { rows: [Row { values: [first(), second()] },
             Row { values: [second(), first()] }] }.rows[first()].values[second()]; }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    assert!(body.contains("= first(), cytlus_temp"), "{body}");
    assert!(body.contains(".cytlus_items[cytlus_temp"), "{body}");
    assert!(!body.contains(").cytlus_items"), "{body}");
    assert!(!body.contains(").values"), "{body}");
    assert_eq!(body.matches("first()").count(), 3, "{body}");
    assert_eq!(body.matches("second()").count(), 3, "{body}");
}

#[test]
fn read_access_inside_assignment_index_keeps_main_place_addressable() {
    let c = generate(
        "fn first() -> i32 { return 0; } fn second() -> i32 { return 1; }
         #[export] fn run() -> i32 {
             let grid: [[i32; 2]; 2] = [[0, 1], [1, 0]];
             let mut target: [[i32; 2]; 2] = [[2, 3], [4, 5]];
             target[grid[first()][second()]] = [6, 7];
             return target[1][0];
         }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    assert!(
        body.contains("= &target.cytlus_items[cytlus_index_i64((cytlus_temp"),
        "{body}"
    );
    assert!(
        body.contains("= cytlus_index_i64(first(), 2u), grid.cytlus_items[cytlus_temp"),
        "{body}"
    );
    assert!(!body.contains("= &("), "{body}");
    assert!(!body.contains("= target"), "{body}");
    assert_eq!(body.matches("first()").count(), 1, "{body}");
    assert_eq!(body.matches("second()").count(), 1, "{body}");
}

#[test]
fn read_access_three_indices_save_checked_results_and_only_two_captures() {
    let c = generate(
        "fn first() -> u8 { return 0; } fn second() -> i64 { return 0; }
         fn third() -> i32 { return 1; }
         #[export] fn run() -> i32 {
             let cube: [[[i32; 2]; 1]; 1] = [[[2, 3]]];
             return cube[first()][second()][third()];
         }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    // 退避するのは境界検査の戻り値なので、添字式の型によらず u64 で持つ
    assert!(body.contains("u64 cytlus_temp0;"), "{body}");
    assert!(body.contains("u64 cytlus_temp1;"), "{body}");
    assert!(!body.contains("cytlus_temp2"), "{body}");
    assert!(body.contains("return cytlus_temp0 = cytlus_index_u64(first(), 1u), cytlus_temp1 = cytlus_index_i64(second(), 1u), cube.cytlus_items[cytlus_temp0].cytlus_items[cytlus_temp1].cytlus_items[cytlus_index_i64(third(), 2u)];"), "{body}");
}

#[test]
fn read_access_single_sensitive_index_needs_no_capture_beside_place_anchor() {
    let c = generate(
        "fn index() -> i32 { return 0; }
         #[export] fn run() -> i32 {
             let mut grid: [[i32; 2]; 2] = [[2, 3], [4, 5]];
             grid[index()][index()] = 8;
             return grid[0][index()];
         }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    assert!(body.contains("cytlus_array_i32_2 *cytlus_temp1;"), "{body}");
    assert!(!body.contains("i32 cytlus_temp"), "{body}");
    assert!(
        body.contains(
            "cytlus_temp1 = &grid.cytlus_items[cytlus_index_i64(index(), 2u)], cytlus_temp0 = &(*cytlus_temp1).cytlus_items[cytlus_index_i64(index(), 2u)], (*cytlus_temp0) = 8;"
        ),
        "{body}"
    );
    assert!(
        body.contains("return grid.cytlus_items[0].cytlus_items[cytlus_index_i64(index(), 2u)];"),
        "{body}"
    );
}

#[test]
fn assignment_place_captures_scalar_and_struct_destinations_before_the_rhs() {
    let c = generate(
        "struct Cell { value: i32 }
         fn first() -> i32 { return 0; } fn second() -> i32 { return 1; }
         fn value() -> i32 { return 7; }
         fn cell() -> Cell { return Cell { value: 8 }; }
         #[export] fn run() -> i32 {
             let mut grid: [[i32; 2]; 2] = [[2, 3], [4, 5]];
             grid[first()][second()] = value();
             let mut cells: [Cell; 2] = [Cell { value: 1 }, Cell { value: 2 }];
             cells[first()] = cell();
             return grid[0][1];
         }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    for text in [
        "cytlus_array_i32_2 *cytlus_temp1;",
        "i32 *cytlus_temp0;",
        "Cell *cytlus_temp2;",
        "cytlus_temp1 = &grid.cytlus_items[cytlus_index_i64(first(), 2u)], cytlus_temp0 = &(*cytlus_temp1).cytlus_items[cytlus_index_i64(second(), 2u)], (*cytlus_temp0) = value();",
        "cytlus_temp2 = &cells.cytlus_items[cytlus_index_i64(first(), 2u)], (*cytlus_temp2) = cell();",
    ] {
        assert!(body.contains(text), "missing {text}: {body}");
    }
    assert!(!body.contains("= grid;"), "{body}");
    assert!(!body.contains("= cells;"), "{body}");
}

#[test]
fn assignment_place_keeps_nested_read_call_aggregate_and_value_plans() {
    let c = generate(
        "struct Box { grid: [[i32; 2]; 2] }
         fn first() -> i32 { return 0; } fn second() -> i32 { return 1; }
         fn choose(a: i32, b: i32) -> i32 { return a; }
         fn make(a: i32, b: i32) -> Box { return Box { grid: [[0, 1], [1, 0]] }; }
         #[export] fn run() -> i32 {
             let mut target: [[i32; 2]; 2] = [[2, 3], [4, 5]];
             target[make(first(), second()).grid[first()][second()]][
                 Box { grid: [[first(), second()], [1, 0]] }.grid[first()][second()]]
                 = choose(first(), second());
             return target[1][1];
         }",
    );
    let body = c.split("i32 run(void) {").nth(1).unwrap();
    assert_eq!(body.matches(" = &").count(), 2, "{body}");
    assert!(body.contains("= &target.cytlus_items["), "{body}");
    assert!(!body.contains("= &(cytlus_temp"), "{body}");
    assert!(!body.contains(").grid"), "{body}");
    assert!(!body.contains("}.grid"), "{body}");
    assert!(!body.contains("make(first(), second())"), "{body}");
    assert!(!body.contains("choose(first(), second())"), "{body}");
    assert_eq!(body.matches("make(").count(), 1, "{body}");
    assert_eq!(body.matches("first()").count(), 5, "{body}");
    assert_eq!(body.matches("second()").count(), 5, "{body}");
}

#[test]
fn assignment_place_adds_only_necessary_anchors_and_reuses_pointer_slots() {
    let c = generate(
        "fn index() -> i32 { return 0; } fn value() -> i32 { return 9; }
         #[export] fn run(i: i32) -> i32 {
             let mut grid: [[i32; 2]; 2] = [[2, 3], [4, 5]];
             grid[0][i] = value();
             grid[index()][0] = 7;
             grid[index()][index()] = 8;
             grid[index()][index()] = value();
             grid[index()][index()] = value();
             return grid[0][0];
         }",
    );
    let body = c.split("i32 run(i32 i) {").nth(1).unwrap();
    assert!(
        body.contains("cytlus_temp0 = &grid.cytlus_items[0].cytlus_items[cytlus_index_i64(i, 2u)], (*cytlus_temp0) = value();"),
        "{body}"
    );
    assert!(
        body.contains("cytlus_temp1 = &grid.cytlus_items[cytlus_index_i64(index(), 2u)], (*cytlus_temp1).cytlus_items[0] = 7;"),
        "{body}"
    );
    assert!(
        body.contains(
            "cytlus_temp1 = &grid.cytlus_items[cytlus_index_i64(index(), 2u)], cytlus_temp0 = &(*cytlus_temp1).cytlus_items[cytlus_index_i64(index(), 2u)], (*cytlus_temp0) = 8;"
        ),
        "{body}"
    );
    assert_eq!(
        body.matches("cytlus_array_i32_2 *cytlus_temp1;").count(),
        1,
        "{body}"
    );
    assert_eq!(body.matches("i32 *cytlus_temp0;").count(), 1, "{body}");
    assert!(!body.contains("cytlus_temp2"), "{body}");
}

#[test]
fn assignment_place_const_and_call_result_rejections_stay_unchanged() {
    for (source, message) in [
        (
            "fn run() { let target: [i32; 1] = [0]; target[0] = 1; }",
            "immutable",
        ),
        (
            "struct Cell { value: i32 } fn run() { let cells: [Cell; 1] = [Cell { value: 0 }]; cells[0].value = 1; }",
            "immutable",
        ),
        (
            "fn make() -> [i32; 1] { return [0]; } fn run() { make()[0] = 1; }",
            "assignment",
        ),
    ] {
        let diagnostics = compile(CompileInput {
            source_name: "place-rejected.cyt",
            source,
        })
        .expect_err("an immutable or temporary destination must be rejected");
        assert!(
            diagnostics
                .diagnostics
                .iter()
                .any(|d| d.message.contains(message)),
            "expected {message}"
        );
    }
}

fn assert_protected_loop(body: &str, condition: &str) {
    let expected =
        format!("while (1) {{\n        if (!({condition})) {{\n            break;\n        }}");
    assert!(body.contains(&expected), "missing protected loop: {body}");
}

#[test]
fn nonliteral_while_is_protected_from_c_loop_termination_assumptions() {
    for condition in ["flag", "!flag", "flag || false", "true && flag"] {
        let c = generate(&format!(
            "#[export] fn run(flag: bool) -> i32 {{ while ({condition}) {{ }} return 1; }}"
        ));
        assert_protected_loop(&c, condition);
    }
    // A constant comparison is still not a source bool literal.
    let c = generate("#[export] fn run() -> i32 { while 1 == 1 {} return 1; }");
    assert_protected_loop(&c, "1 == 1");
}

#[test]
fn literal_while_conditions_keep_their_existing_constant_c_form() {
    let c = generate("#[export] fn run() -> i32 { while false {} while true {} return 1; }");
    assert!(c.contains("while (false) {"), "{c}");
    assert!(c.contains("while (true) {"), "{c}");
    assert!(!c.contains("break;"), "{c}");
}

#[test]
fn protected_loop_guard_contains_the_complete_short_circuit_capture() {
    let c = generate(
        "fn left() -> i32 { return 1; } fn right() -> i32 { return 2; }
         #[export] fn run(flag: bool) -> i32 {
             while flag && (left() < right()) { return left(); }
             return right();
         }",
    );
    let body = c.split("i32 run(bool flag) {").nth(1).unwrap();
    assert_protected_loop(
        body,
        "flag && (cytlus_temp0 = left(), cytlus_temp0 < right())",
    );
    assert!(
        body.contains("}\n        return left();\n    }\n    return right();"),
        "{body}"
    );
    assert!(
        !body.split("while (1)").next().unwrap().contains("= left()"),
        "{body}"
    );
}

#[test]
fn control_flow_capture_slots_are_full_expression_local_and_activation_local() {
    let c = generate(
        "fn left() -> i32 { return 1; } fn right() -> i32 { return 2; }
         fn pair(a: i32, b: i32) -> i32 { return a; }
         #[export] fn run(n: i32) -> i32 {
             if left() < right() { pair(left(), right()); }
             else if left() == right() { pair(right(), left()); }
             if n == 0 { return 1; }
             return pair(left(), run(n - 1));
         }",
    );
    let body = c.split("i32 run(i32 n) {").nth(1).unwrap();
    for text in [
        "i32 cytlus_temp1;",
        "if (cytlus_temp1 = left(), cytlus_temp1 < right()) {\n        cytlus_temp1 = left(), pair(cytlus_temp1, right());",
        "} else if (cytlus_temp1 = left(), cytlus_temp1 == right()) {\n        cytlus_temp1 = right(), pair(cytlus_temp1, left());",
        "return cytlus_temp1 = left(), pair(cytlus_temp1, run((cytlus_temp0 = n, cytlus_checked_sub_i32(cytlus_temp0, 1))));",
    ] {
        assert!(body.contains(text), "missing {text}: {body}");
    }
    assert_eq!(body.matches("i32 cytlus_temp1;").count(), 1, "{body}");
    assert!(!c.contains("static i32 cytlus_temp"), "{c}");
}

#[test]
#[should_panic(expected = "missing protected loop")]
fn protected_loop_structural_oracle_rejects_the_preprotection_shape() {
    // Deliberately regress only the outer loop/guard shape. This negative control
    // must fail even on compilers that happen not to exploit C11 6.8.5p6.
    assert_protected_loop("while (flag) {\n    }", "flag");
}
