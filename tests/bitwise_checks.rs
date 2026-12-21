//! 生成 C のbitwise演算の形（comma形、helperの出現順・回数）を、実際のcompile結果で
//! 固定する（design.md File Structure Plan）。診断と定数式境界のcompile API境界も
//! ここで検査する（design.md Testing Strategy Integration Tests「compile API」
//! 「定数式範囲の対照」）。
//!
//! Requirements: 1.3, 1.4, 1.5, 1.6, 1.8, 1.9, 1.10, 4.4, 4.5, 4.6, 4.7, 4.8, 4.9,
//! 5.1, 5.2, 5.3, 5.4, 5.5, 5.6, 5.7, 6.2, 6.3, 6.4

use cytlus::{CompileInput, compile};

fn compile_str(source: &str) -> String {
    compile(CompileInput {
        source_name: "test.cyt",
        source,
    })
    .expect("a valid bitwise program must compile")
}

/// 拒否される入力を`compile`へ通し、診断集合を返します。
///
/// `compile`は診断が1件でもあればコード生成を行わないため（`src/lib.rs`）、
/// `Err`であること自体が「Cを出力しない」ことの証拠です。
fn reject(source: &str) -> Vec<String> {
    match compile(CompileInput {
        source_name: "test.cyt",
        source,
    }) {
        Ok(c_code) => panic!("expected `{source}` to be rejected, but it compiled: {c_code}"),
        Err(failure) => {
            assert!(!failure.diagnostics.is_empty(), "{source}");
            failure
                .diagnostics
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect()
        }
    }
}

const BINARY_OPERATORS: [(&str, &str); 3] = [("&", "and"), ("|", "or"), ("^", "xor")];
const INT_TYPES: [&str; 8] = ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"];

/// 二項3演算子とNotのhelper名・使用回数を組にしたcase table。
const HELPER_ONCE_CASES: [(&str, &str); 4] = [
    ("and", "left & right"),
    ("or", "left | right"),
    ("xor", "left ^ right"),
    ("not", "~left"),
];

#[test]
fn each_bitwise_helper_including_not_is_emitted_exactly_once_before_the_user_function() {
    // design.md BitwiseLowering: 使用されたhelperだけを既存helper群の後、
    // ユーザー関数の前へ出力する。2箇所で使っても定義は1個。
    for (op_name, body) in HELPER_ONCE_CASES {
        let source = format!(
            "#[export] fn f(left: u8, right: u8) -> u8 {{ return {body}; }}\n\
             #[export] fn g(left: u8, right: u8) -> u8 {{ return {body}; }}\n"
        );
        let c_code = compile_str(&source);

        let helper_signature = format!("static inline u8 cytlus_bitwise_{op_name}_u8");
        assert_eq!(
            c_code.matches(&helper_signature).count(),
            1,
            "the helper must be defined exactly once even when used twice: {c_code}"
        );

        let helper_pos = c_code
            .find(&helper_signature)
            .expect("the helper must be emitted");
        let f_pos = c_code
            .find("u8 f(u8 left, u8 right)")
            .expect("the first caller must be emitted");
        let g_pos = c_code
            .find("u8 g(u8 left, u8 right)")
            .expect("the second caller must be emitted");
        assert!(helper_pos < f_pos, "{c_code}");
        assert!(helper_pos < g_pos, "{c_code}");
    }
}

#[test]
fn generated_bitwise_source_never_contains_a_raw_c_tilde_outside_comments() {
    // design.md BitwiseHelper: NotはCの`~`ではなく`UINT64_MAX ^`で表す。生成された
    // ユーザーコード・helper本文のどちらにも素の`~`が現れてはならない。
    let c_code = compile_str(
        "#[export] fn f(a: u8, b: i8, c: i32) -> i32 {\n\
             let x: u8 = ~a;\n\
             let y: i8 = ~b;\n\
             let z: i32 = ~c & 255;\n\
             return z;\n\
         }\n",
    );

    let without_comments: String = c_code
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !without_comments.contains('~'),
        "generated C must not contain a raw `~` outside comments: {c_code}"
    );
    assert!(
        c_code.contains("UINT64_MAX ^"),
        "the Not helper must use `UINT64_MAX ^`: {c_code}"
    );
}

// --- コンパイラ入口での診断と受理（design.md「compile API」） ---

#[test]
fn all_eight_integer_types_are_accepted_by_every_bitwise_operator() {
    for ty in INT_TYPES {
        for (operator, _) in BINARY_OPERATORS {
            compile_str(&format!(
                "fn f(a: {ty}, b: {ty}) -> {ty} {{ return a {operator} b; }}"
            ));
        }
        compile_str(&format!("fn f(a: {ty}) -> {ty} {{ return ~a; }}"));
    }
}

#[test]
fn non_integer_and_mismatched_operands_are_rejected_with_the_core_type_checking_diagnostic() {
    // Requirement 1.3, 1.4: 非整数オペランド。
    assert_eq!(
        reject("fn f(a: f64, b: f64) -> f64 { return a & b; }"),
        ["`&` does not accept `f64`"]
    );
    assert_eq!(
        reject("fn f(a: f64) -> f64 { return ~a; }"),
        ["`~` does not accept `f64`"]
    );

    // Requirement 1.5: `core-type-checking-and-inference`の型不一致診断を流用する。
    // 文言そのものが判別力を持つので完全一致で確認する。
    for (operator, _) in BINARY_OPERATORS {
        assert_eq!(
            reject(&format!(
                "fn f(a: u8, b: u16) -> u8 {{ return a {operator} b; }}"
            )),
            ["expected `u8`, found `u16`"],
            "{operator}"
        );
        assert_eq!(
            reject(&format!(
                "fn f(a: i8, b: u8) -> i8 {{ return a {operator} b; }}"
            )),
            ["expected `i8`, found `u8`"],
            "{operator}"
        );
    }
    // suffixと文脈の不一致
    assert_eq!(
        reject("fn f() -> u8 { let a: u8 = 1i16 & 1; return a; }"),
        ["expected `u8`, found `i16`"]
    );
    // 確定した型に対するliteral値域外
    assert_eq!(
        reject("fn f() -> u8 { let a: u8 = 300 & 1; return a; }"),
        ["`300` does not fit in `u8`"]
    );
}

#[test]
fn bool_operands_are_rejected_as_a_general_non_integer_case_not_as_short_circuit_logic() {
    // Requirement 1.9: 両辺boolを短絡しない論理演算として受理しない。一般規則どおり
    // 両オペランドを個別に「整数型でない」として拒否する（2件の診断）。
    for (operator, _) in BINARY_OPERATORS {
        let message = format!("`{operator}` does not accept `bool`");
        assert_eq!(
            reject(&format!(
                "fn f(a: bool, b: bool) -> bool {{ return a {operator} b; }}"
            )),
            [message.clone(), message.clone()],
            "{operator}"
        );

        // 片側だけboolでも同じ「整数型でない」規則で拒否する。
        assert_eq!(
            reject(&format!(
                "fn f(a: bool) -> i32 {{ return a {operator} 1; }}"
            )),
            [message],
            "{operator}"
        );
    }
}

#[test]
fn pending_float_operands_are_rejected_without_panicking_for_every_operator() {
    // design.md「保留floatの失敗保証」: 接尾辞なしfloatどうし、float／整数の両方向、
    // 既知f32／f64との組合せを、二項3演算それぞれで確認する。`compile`がpanicすれば
    // このテスト自体が失敗するため、成功はpanicなしの証拠を兼ねる。
    //
    // `let x = ...; return 0;` の形を使う。`return {expr}` は関数の戻り型を期待型として
    // オペランドへ供給してしまい（`type_infix`のsupply）、期待型がないときだけ通る
    // `lift_pending`のガード（design.md BitwiseTypingの`BinaryKind::Bitwise`除外。
    // `PendingFloat`を持ち上げない分岐）と、`~`の保留経路（同節「期待型がなければ」）を素通りする。
    // 期待型のない`let x = ...;`でだけ、そのガードと、確定後の「演算子は非整数を
    // 受け付けない」診断（`operator_span`に1件）を実際に通す。
    let operand_pairs = [
        ("1.0", "2.0", "f64"),
        ("1.0", "2", "f64"),
        ("2", "1.0", "f64"),
        ("1.0f32", "2.0f32", "f32"),
        ("1.0f64", "2.0", "f64"),
    ];
    for (operator, _) in BINARY_OPERATORS {
        for (left, right, width) in operand_pairs {
            let source =
                format!("fn f() -> i32 {{ let x = {left} {operator} {right}; return 0; }}");
            assert_eq!(
                reject(&source),
                [format!("`{operator}` does not accept `{width}`")]
            );
        }
    }

    // 前置`~`も同様に確認する。`return ~{operand}`だと戻り型`i32`が整数なので
    // `~`のsupplyへ渡り（`expected.is_integer()`）、`let`と違う経路になる。
    // 期待型なしを実際に通すため`let`の初期値位置を使う。
    for (operand, width) in [("1.0", "f64"), ("1.0f32", "f32"), ("1.0f64", "f64")] {
        assert_eq!(
            reject(&format!(
                "fn f() -> i32 {{ let x = ~{operand}; return 0; }}"
            )),
            [format!("`~` does not accept `{width}`")]
        );
    }

    // 既存経路の対照: shift・remainderは変わらず同じ形で拒否される。
    assert_eq!(
        reject("fn f() -> i32 { return 1.0 << 2.0; }"),
        ["`<<` does not accept `f64`"]
    );
    assert_eq!(
        reject("fn f() -> i32 { return 1.0 % 2.0; }"),
        ["`%` does not accept `f64`"]
    );
}

#[test]
fn logical_operators_still_reject_integers() {
    // Requirement 1.10: `&&`・`||`・`!`はboolのままで整数を受理しない。
    assert_eq!(
        reject("fn f(a: i32, b: i32) -> bool { return a && b; }"),
        ["`&&` does not accept `i32`", "`&&` does not accept `i32`"]
    );
    assert_eq!(
        reject("fn f(a: i32, b: i32) -> bool { return a || b; }"),
        ["`||` does not accept `i32`", "`||` does not accept `i32`"]
    );
    assert_eq!(
        reject("fn f(a: i32) -> bool { return !a; }"),
        ["`!` does not accept `i32`"]
    );
}

// --- 定数式境界（design.md「定数式範囲の対照（4.5）」） ---

#[test]
fn no_value_based_rejection_for_the_signed_minimum_operand() {
    // Requirement 4.3/4.4: `~(-128i8)`は`-(-128i8)`と違い停止も拒否もしない。
    let c_code = compile_str("#[export] fn f() -> i8 { return ~(-128i8); }");
    assert!(c_code.contains("cytlus_bitwise_not_i8(-128)"), "{c_code}");
}

#[test]
fn a_known_shift_count_hidden_behind_bitwise_not_is_accepted_and_keeps_the_existing_shift_helper() {
    // 表の行1: `1i8 << ~-9`は`eval_integer_const`が`~`を越えないためコンパイル時の
    // shift量診断にならず、既存のchecked shift helperが実行時に検査する。
    let c_code = compile_str("#[export] fn f() -> i8 { return 1i8 << ~-9; }");
    assert!(
        c_code.contains("cytlus_checked_shl_i8(cytlus_temp0, cytlus_bitwise_not_i8(-9))"),
        "{c_code}"
    );

    // 対照: 定数畳み込みされたリテラルの`8`は既存どおりコンパイル時に拒否される。
    assert_eq!(
        reject("fn f() -> i8 { return 1i8 << 8; }"),
        ["shift count `8` is out of range for `i8`: expected 0 to 7"]
    );
}

#[test]
fn a_pending_shift_count_hidden_behind_bitwise_not_defers_to_the_runtime_check_after_finalizing() {
    // 表の行2: `let x = (1 << ~-9) & 1i8;`。外側の`& 1i8`からi8へ確定しても、shift量の
    // 定数畳み込みは`~`を越えないので実行時検査のままになる。生成された呼出しの`_i8`
    // 接尾辞が、確定がi8へ届いたことの証拠になる。
    let c_code = compile_str("#[export] fn f() -> i8 { let x = (1 << ~-9) & 1i8; return x; }");
    assert!(
        c_code.contains("cytlus_checked_shl_i8(cytlus_temp1, cytlus_bitwise_not_i8(-9))"),
        "{c_code}"
    );

    // 対照: `(1 << 8) & 1i8`は内側のshift量がリテラルの`8`のままコンパイル時に拒否される。
    assert_eq!(
        reject("fn f() -> i8 { let x = (1 << 8) & 1i8; return x; }"),
        ["shift count `8` is out of range for `i8`: expected 0 to 7"]
    );
}

#[test]
fn zero_divisor_hidden_behind_bitwise_not_is_accepted_and_keeps_the_existing_checked_helper() {
    // 表の行3: `~-1`は0になるため除数0で実行時にtrapするが、コンパイル時には拒否しない。
    let div_c = compile_str("#[export] fn f() -> i32 { return 1 / (~-1); }");
    assert!(
        div_c.contains("cytlus_checked_div_i32(cytlus_temp0, cytlus_bitwise_not_i32(-1))"),
        "{div_c}"
    );
    let rem_c = compile_str("#[export] fn f() -> i32 { return 1 % (~-1); }");
    assert!(
        rem_c.contains("cytlus_checked_rem_i32(cytlus_temp0, cytlus_bitwise_not_i32(-1))"),
        "{rem_c}"
    );

    // 対照: リテラルの`0`は既存どおりコンパイル時に拒否される。
    assert_eq!(
        reject("fn f() -> i32 { return 1 / 0; }"),
        ["division by zero"]
    );
    assert_eq!(
        reject("fn f() -> i32 { return 1 % 0; }"),
        ["remainder by zero"]
    );
}

#[test]
fn bitwise_not_over_zero_is_not_misread_as_unary_minus_and_does_not_trap() {
    // 表の行4: `~`を単項`-`と誤認すると除数を0と事前診断してしまう対照。`~0`は-1であり、
    // 除数0の診断・停止のどちらにもならない。
    let div_c = compile_str("#[export] fn f() -> i32 { return 1 / (~0); }");
    assert!(
        div_c.contains("cytlus_checked_div_i32(cytlus_temp0, cytlus_bitwise_not_i32(0))"),
        "{div_c}"
    );
    let rem_c = compile_str("#[export] fn f() -> i32 { return 1 % (~0); }");
    assert!(
        rem_c.contains("cytlus_checked_rem_i32(cytlus_temp0, cytlus_bitwise_not_i32(0))"),
        "{rem_c}"
    );
}

#[test]
fn a_cast_value_hidden_behind_bitwise_not_is_accepted_and_keeps_the_existing_cast_helper() {
    // 表の行5: `(~(-129i16)) as i8`は128になり、既存のchecked cast helperが実行時に検査する。
    let c_code = compile_str("#[export] fn f() -> i8 { return (~(-129i16)) as i8; }");
    assert!(
        c_code.contains("cytlus_cast_i16_to_i8(cytlus_bitwise_not_i16(-129))"),
        "{c_code}"
    );

    // 対照: リテラルの`128i16 as i8`は既存どおりコンパイル時に拒否される。
    assert_eq!(
        reject("fn f() -> i8 { return 128i16 as i8; }"),
        ["`128` does not fit in `i8`"]
    );
}

#[test]
fn a_bitwise_and_shift_count_is_accepted_and_its_type_mismatched_pair_is_rejected() {
    // Requirement 4.6/4.7: `1i8 << (8 & 15)`はshift量が整数定数式でないため実行時検査へ回って受理し、
    // 既存のshift helperを保つ。`1i8 << (1u8 & 1u8)`はshift量の型がu8で左のi8と異なるため
    // 左右同型の診断で拒否する。
    let c_code = compile_str("#[export] fn f() -> i8 { return 1i8 << (8 & 15); }");
    assert!(c_code.contains("cytlus_checked_shl_i8("), "{c_code}");
    assert!(c_code.contains("cytlus_bitwise_and_i8("), "{c_code}");

    // shift量の型不一致で拒否されることを、shift量の値域診断と見分けが付く文言で確認する。
    assert_eq!(
        reject("fn f() -> i8 { return 1i8 << (1u8 & 1u8); }"),
        ["expected `i8`, found `u8`"]
    );
}

#[test]
fn existing_checked_arithmetic_still_emits_its_helper_when_mixed_with_bitwise() {
    // Requirement 4.8/4.9: bitwiseと混在してもchecked算術・shiftのhelperと停止は変えない。
    // `needs_trap`はbitwise計画を条件に含めないため（design.md BitwiseLowering）、trapの
    // 有無は混在するchecked算術の有無だけで決まる。
    let add_after = compile_str("#[export] fn f(a: i32, b: i32) -> i32 { return (a & b) + 1; }");
    assert!(add_after.contains("cytlus_checked_add_i32("), "{add_after}");
    assert!(add_after.contains("cytlus_bitwise_and_i32("), "{add_after}");
    assert!(
        add_after.contains("cytlus_trap"),
        "checked add after `&` must still gain a trap entry: {add_after}"
    );

    let add_before = compile_str("#[export] fn f(a: i32, b: i32) -> i32 { return (a + 1) & b; }");
    assert!(
        add_before.contains("cytlus_checked_add_i32("),
        "{add_before}"
    );
    assert!(
        add_before.contains("cytlus_bitwise_and_i32("),
        "{add_before}"
    );
    assert!(
        add_before.contains("cytlus_trap"),
        "checked add inside a `&` operand must still gain a trap entry: {add_before}"
    );
}

// --- 評価回数・入れ子・名前・使用helper・文脈別括弧（design.md BitwiseNames／Lowering） ---

#[test]
fn each_binary_bitwise_operand_is_a_single_call_with_the_left_call_inside_the_comma() {
    // design.md BitwiseLowering: `temp = lhs, helper(temp, rhs)`。オペランドを関数呼出しに
    // すると、生成本文に呼出し文字列が1回しか現れないことで「1回だけ評価」を確認できる。
    // 識別子の再利用では、生成側が誤って式を複製してもテキストは変わらず見分けが付かない。
    for (operator, op_name) in BINARY_OPERATORS {
        let source = format!(
            "fn l() -> u8 {{ return 1; }}\nfn r() -> u8 {{ return 2; }}\n#[export] fn f() -> u8 {{ return l() {operator} r(); }}\n"
        );
        let c_code = compile_str(&source);

        let expected =
            format!("return cytlus_temp0 = l(), cytlus_bitwise_{op_name}_u8(cytlus_temp0, r());");
        assert!(c_code.contains(&expected), "{operator}: {c_code}");
        assert_eq!(
            c_code.matches("l()").count(),
            1,
            "the left operand call must appear exactly once: {c_code}"
        );
        assert_eq!(
            c_code.matches("r()").count(),
            1,
            "the right operand call must appear exactly once: {c_code}"
        );
        // `expected`の完全一致自体が、`l()`がcommaの左側でhelper呼出しより先に
        // 評価されることの証拠になる。
    }
}

#[test]
fn bitwise_not_operand_is_evaluated_by_exactly_one_call() {
    // design.md BitwiseLowering: 前置は`helper(value)`。二項のcomma形と違い、
    // site用の一時変数を持たない（design.md BitwiseNames）。
    let c_code =
        compile_str("fn v() -> u8 { return 3; }\n#[export] fn f() -> u8 { return ~v(); }\n");
    assert!(
        c_code.contains("return cytlus_bitwise_not_u8(v());"),
        "{c_code}"
    );
    assert_eq!(
        c_code.matches("v()").count(),
        1,
        "the operand call must appear exactly once: {c_code}"
    );
    assert!(
        !c_code.contains("cytlus_temp"),
        "a prefix bitwise site must not allocate a temporary: {c_code}"
    );
}

#[test]
fn nested_bitwise_sites_each_get_their_own_temp_with_no_reuse_in_one_function() {
    // design.md BitwiseNames/BitwiseLowering: 入れ子はsiteごとに別tempを持つ。値では
    // 結合方向を観測できないため（2.15）、生成形の一致で別siteの証拠にする。
    let right_nested =
        compile_str("#[export] fn f(a: i32, b: i32, c: i32) -> i32 { return a & (b & c); }");
    assert!(
        right_nested.contains(
            "return cytlus_temp0 = a, cytlus_bitwise_and_i32(cytlus_temp0, (cytlus_temp1 = b, cytlus_bitwise_and_i32(cytlus_temp1, c)));"
        ),
        "{right_nested}"
    );
    assert!(right_nested.contains("i32 cytlus_temp0;"), "{right_nested}");
    assert!(right_nested.contains("i32 cytlus_temp1;"), "{right_nested}");

    let left_assoc =
        compile_str("#[export] fn f(a: i32, b: i32, c: i32) -> i32 { return (a & b) & c; }");
    assert!(
        left_assoc.contains(
            "return cytlus_temp0 = (cytlus_temp1 = a, cytlus_bitwise_and_i32(cytlus_temp1, b)), cytlus_bitwise_and_i32(cytlus_temp0, c);"
        ),
        "{left_assoc}"
    );
    assert!(left_assoc.contains("i32 cytlus_temp0;"), "{left_assoc}");
    assert!(left_assoc.contains("i32 cytlus_temp1;"), "{left_assoc}");

    let mixed_nest = compile_str(
        "#[export] fn f(a: i32, b: i32, c: i32, d: i32) -> i32 { return (a | b) ^ (c & d); }",
    );
    assert!(
        mixed_nest.contains(
            "return cytlus_temp0 = (cytlus_temp1 = a, cytlus_bitwise_or_i32(cytlus_temp1, b)), cytlus_bitwise_xor_i32(cytlus_temp0, (cytlus_temp2 = c, cytlus_bitwise_and_i32(cytlus_temp2, d)));"
        ),
        "{mixed_nest}"
    );
    for decl in [
        "i32 cytlus_temp0;",
        "i32 cytlus_temp1;",
        "i32 cytlus_temp2;",
    ] {
        assert!(mixed_nest.contains(decl), "{mixed_nest}");
    }
    // 3siteそれぞれ別のtempであり、どのtempも2回代入されない（再利用されない）。
    for temp in ["cytlus_temp0", "cytlus_temp1", "cytlus_temp2"] {
        assert_eq!(
            mixed_nest.matches(&format!("{temp} = ")).count(),
            1,
            "temp `{temp}` must be assigned exactly once: {mixed_nest}"
        );
    }
}

#[test]
fn user_identifiers_that_look_like_generated_bitwise_names_do_not_collide() {
    // design.md BitwiseNames: 既存名の割当て完了後にhelper名群を追加するため、ユーザーの
    // 同名宣言が先に生成Cの名前を取り、実際のhelper・site temp・共有名の側が改名される。
    let c_code = compile_str(
        "#[export] fn cytlus_bitwise_and_i32(a: i32, b: i32) -> i32 {\n\
             let cytlus_temp0: i32 = a;\n\
             let cytlus_value: i32 = b;\n\
             let cytlus_bitwise_bits: i32 = a + b;\n\
             let cytlus_narrow: i8 = cytlus_bitwise_bits as i8;\n\
             return (cytlus_temp0 & cytlus_value) + (cytlus_narrow as i32);\n\
         }\n",
    );

    // ユーザーの関数名はそのまま使われる。
    assert!(
        c_code.contains("i32 cytlus_bitwise_and_i32(i32 a, i32 b) {"),
        "{c_code}"
    );
    // 実際のAnd/i32 helperはユーザー名と衝突するため改名される。
    assert!(
        c_code.contains("static inline i32 cytlus_bitwise_and_i32_0("),
        "{c_code}"
    );
    assert!(
        c_code.contains("cytlus_bitwise_and_i32_0(cytlus_temp2, cytlus_value)"),
        "{c_code}"
    );
    // ユーザーのローカル変数`cytlus_temp0`はそのまま使われ、実際のsite tempは改名される。
    assert!(c_code.contains("i32 cytlus_temp0 = a;"), "{c_code}");
    assert!(c_code.contains("i32 cytlus_temp0_0;"), "{c_code}");
    // ユーザーのローカル変数`cytlus_value`はそのまま使われ、共有のcast値引数名は改名される。
    assert!(c_code.contains("i32 cytlus_value = b;"), "{c_code}");
    assert!(c_code.contains("cytlus_value_0"), "{c_code}");
    // ユーザーのローカル変数`cytlus_bitwise_bits`はそのまま使われ、helper本体が内部で使う
    // 同名のローカル（design.md BitwiseHelperの`bits`）の側が改名される。base名を
    // 使い切る形の衝突なので、BitwiseNamesが割当て済み名だけを渡す経路がここで検査される。
    assert!(c_code.contains("i32 cytlus_bitwise_bits ="), "{c_code}");
    assert!(
        c_code.contains("u32 cytlus_bitwise_bits_0 = (u32)((u64)cytlus_bitwise_value"),
        "{c_code}"
    );
}

#[test]
fn block_scope_identifiers_that_look_like_fixed_width_typedefs_do_not_collide() {
    // design.md Testing Strategy「typedefに似たユーザー名との衝突」。`uint8_t`・`int32_t`・
    // `uint64_t`はブロックスコープでは拒否・改名の対象にならない（`u8`のような別名そのものや
    // ファイルスコープの`uint32_t`関数名などは既存のcreserved規則で拒否される別経路であり、
    // ここではその規則が及ばないブロックスコープでの衝突回避を検査する）。
    let c_code = compile_str(
        "#[export] fn f(uint8_t: u8, int32_t: u8) -> u8 {\n\
             let uint64_t: u8 = uint8_t & int32_t;\n\
             return ~uint64_t;\n\
         }\n",
    );

    // ユーザーの引数・ローカル名はそのまま使われる。
    assert!(
        c_code.contains("u8 f(u8 uint8_t, u8 int32_t) {"),
        "{c_code}"
    );
    assert!(
        c_code.contains(
            "u8 uint64_t = (cytlus_temp0 = uint8_t, cytlus_bitwise_and_u8(cytlus_temp0, int32_t));"
        ),
        "{c_code}"
    );
    assert!(
        c_code.contains("return cytlus_bitwise_not_u8(uint64_t);"),
        "{c_code}"
    );
    // helper名・site tempは割当て済みの生成名のままで、ユーザー名と衝突していない。
    assert!(
        c_code.contains(
            "static inline u8 cytlus_bitwise_and_u8(u8 cytlus_bitwise_value, u8 cytlus_bitwise_rhs) {"
        ),
        "{c_code}"
    );
    assert!(
        c_code.contains("static inline u8 cytlus_bitwise_not_u8(u8 cytlus_bitwise_value) {"),
        "{c_code}"
    );
    // Cytlusのtypedefそのもの（`u8`・`u64`）も生成のまま、ユーザー名によって奪われていない。
    assert!(c_code.contains("typedef uint8_t u8;"), "{c_code}");
    assert!(c_code.contains("typedef uint64_t u64;"), "{c_code}");
}

#[test]
fn a_bitwise_only_u8_and_program_emits_exactly_its_own_helper_a_section_and_no_trap() {
    // design.md BitwiseLowering: 使用されたhelperだけを出力する。u8の`&`だけを使う
    // プログラムはAnd/u8だけを持ち、Or/Xor/Notは出力しない。見出しは使用時だけ現れ、
    // `needs_trap`はbitwise計画を条件に含めないためtrapも付かない。
    let c_code = compile_str("#[export] fn f(a: u8, b: u8) -> u8 { return a & b; }");
    assert_eq!(
        c_code.matches("static inline").count(),
        1,
        "only one helper (the used And/u8) may be emitted: {c_code}"
    );
    assert!(c_code.contains("cytlus_bitwise_and_u8("), "{c_code}");
    for unused in [
        "cytlus_bitwise_or_u8(",
        "cytlus_bitwise_xor_u8(",
        "cytlus_bitwise_not_u8(",
    ] {
        assert!(
            !c_code.contains(unused),
            "an unused helper must not be emitted: {unused} in {c_code}"
        );
    }
    assert!(c_code.contains("// Bitwise Helpers"), "{c_code}");
    assert!(
        !c_code.contains("cytlus_trap"),
        "a bitwise-only program must not gain a trap entry: {c_code}"
    );

    // design.md BitwiseLowering: 空なら見出し・空行も追加しない。同等のbitwiseを
    // 含まないプログラムと比較し、helper節そのものが現れないことを確認する。
    let without_bitwise = compile_str("#[export] fn f(a: u8, b: u8) -> u8 { return a + b; }");
    assert!(
        !without_bitwise.contains("// Bitwise Helpers"),
        "{without_bitwise}"
    );
    assert!(
        !without_bitwise.contains("cytlus_bitwise"),
        "{without_bitwise}"
    );
}

#[test]
fn comma_form_is_parenthesized_as_a_function_call_argument() {
    // design.md BitwiseLowering: commaの括弧は呼出し引数に必要なときだけ付く
    // (`AssignmentValue`文脈のComma判定)。
    let c_code = compile_str(
        "fn g(x: u8) -> u8 { return x; }\n#[export] fn f(a: u8, b: u8) -> u8 { return g(a & b); }\n",
    );
    assert!(
        c_code.contains("return g((cytlus_temp0 = a, cytlus_bitwise_and_u8(cytlus_temp0, b)));"),
        "{c_code}"
    );
}

#[test]
fn comma_form_is_parenthesized_as_an_assignment_value() {
    // `let`の初期値とプレーンな代入の両方が`AssignmentValue`文脈を通る。
    let let_form =
        compile_str("#[export] fn f(a: u8, b: u8) -> u8 { let x: u8 = a & b; return x; }");
    assert!(
        let_form.contains("u8 x = (cytlus_temp0 = a, cytlus_bitwise_and_u8(cytlus_temp0, b));"),
        "{let_form}"
    );

    let assign_form = compile_str(
        "#[export] fn f(a: u8, b: u8) -> u8 { let mut x: u8 = 0; x = a & b; return x; }",
    );
    assert!(
        assign_form.contains("x = (cytlus_temp0 = a, cytlus_bitwise_and_u8(cytlus_temp0, b));"),
        "{assign_form}"
    );
}

#[test]
fn comma_form_keeps_its_grouping_in_if_and_protected_while_conditions() {
    // Cytlusのif/while条件はbool型を要求するため、bitwiseの結果を直接条件には書けない
    // （`BITWISE-PRECEDENCE`により`&`は`!=`より強く結合する）。条件全体としては、
    // if条件と、恒真while先頭の否定guard内でもbitwise comma式だけを括る。
    // Condition文脈自体はComma形へ二重に括弧を足さない。
    let if_form = compile_str(
        "#[export] fn f(a: u8, b: u8) -> u8 { if ((a & b) != 0) { return 1; } return 0; }",
    );
    assert!(
        if_form.contains("if ((cytlus_temp0 = a, cytlus_bitwise_and_u8(cytlus_temp0, b)) != 0) {"),
        "{if_form}"
    );

    let while_form = compile_str(
        "#[export] fn f(a: u8, b: u8) -> u8 { let x: u8 = 0; while ((a & b) != x) { return 1; } return 0; }",
    );
    assert!(
        while_form.contains("while (1) {\n        if (!((cytlus_temp0 = a, cytlus_bitwise_and_u8(cytlus_temp0, b)) != x)) {"),
        "{while_form}"
    );
}

#[test]
fn comma_form_is_parenthesized_as_the_operand_of_another_operator() {
    let add_operand = compile_str("#[export] fn f(a: u8, b: u8) -> u8 { return (a & b) + 1; }");
    assert!(
        add_operand.contains(
            "return cytlus_temp0 = (cytlus_temp1 = a, cytlus_bitwise_and_u8(cytlus_temp1, b)), cytlus_checked_add_u8(cytlus_temp0, 1);"
        ),
        "{add_operand}"
    );

    let eq_operand = compile_str("#[export] fn f(a: u8, b: u8) -> bool { return (a & b) == 0; }");
    assert!(
        eq_operand
            .contains("return (cytlus_temp0 = a, cytlus_bitwise_and_u8(cytlus_temp0, b)) == 0;"),
        "{eq_operand}"
    );

    // Requirement 1.8/2.5系: `==`だけでなく順序比較（`<`）も親に取り得ることを固定する。
    let lt_operand =
        compile_str("#[export] fn f(a: u8, b: u8, c: u8) -> bool { return (a & b) < c; }");
    assert!(
        lt_operand
            .contains("return (cytlus_temp0 = a, cytlus_bitwise_and_u8(cytlus_temp0, b)) < c;"),
        "{lt_operand}"
    );
}

#[test]
fn comma_form_is_bare_in_return_and_grouped_in_the_bounds_helper_argument() {
    // helperの実引数では、comma式を引数の区切りと区別するために括弧が要る。
    let return_form = compile_str("#[export] fn f(a: u8, b: u8) -> u8 { return a & b; }");
    assert!(
        return_form.contains("return cytlus_temp0 = a, cytlus_bitwise_and_u8(cytlus_temp0, b);"),
        "{return_form}"
    );

    let index_form = compile_str(
        "#[export] fn f(i: i32) -> i32 { let arr: [i32; 4] = [1, 2, 3, 4]; return arr[i & 3]; }",
    );
    assert!(
        index_form.contains(
            "return arr.cytlus_items[cytlus_index_i64((cytlus_temp0 = i, cytlus_bitwise_and_i32(cytlus_temp0, 3)), 4u)];"
        ),
        "{index_form}"
    );

    // `~i & 3`もtemp1個で済む。Notは単一引数呼出しでsite用tempを持たないため、
    // commaの左側には`~`のhelper呼出しがそのまま入り、外側の`&`だけがtempを使う。
    let not_index_form = compile_str(
        "#[export] fn f(i: i32) -> i32 { let arr: [i32; 4] = [1, 2, 3, 4]; return arr[~i & 3]; }",
    );
    assert!(
        not_index_form.contains(
            "return arr.cytlus_items[cytlus_index_i64((cytlus_temp0 = cytlus_bitwise_not_i32(i), cytlus_bitwise_and_i32(cytlus_temp0, 3)), 4u)];"
        ),
        "{not_index_form}"
    );
}
