use super::super::tests::{check_c, with_generator};
use crate::TargetProfile::{self, Freestanding, Hosted};
use crate::codegen::CodeGenerator;
use crate::types::{AllocLeaf, AllocOperation, AllocType};

const PROFILES: [TargetProfile; 2] = [Hosted, Freestanding];

const HARNESS: &str = include_str!("harness.c");

/// 領域の順と容量は `harness.c` の `regions` の添字と対応します。
const OPERATIONS: &str = "import std; import alloc;
    fn cycle(a: &mut alloc.Fixed, n: i64) -> std.Result<Unit, alloc.Error> {
        let mut b = a.alloc(n)?;
        defer a.free(b);
        a.resize(&mut b, 16)?;
        return std.Result::<Unit, alloc.Error>::Ok(());
    }
    #[export] fn cycles(n: i64) {
        let mut a = alloc.fixed(16);
        cycle(&mut a, n);
        alloc.finish(a);
        alloc.finish(alloc.fixed(100));
        alloc.finish(alloc.fixed(6));
        alloc.finish(alloc.fixed(6));
    }";

/// 生成名を `harness.c` が使うマクロと型名へ結び付けます。
fn bindings(generator: &CodeGenerator<'_>) -> String {
    let names = &generator.names.alloc;
    let control = names.control.as_ref().unwrap();
    let block = names.block.as_ref().unwrap();
    let buffer = names.buffer.as_ref().unwrap();
    let mut macros = vec![
        ("BASE", control.base.clone()),
        ("CAPACITY", control.capacity.clone()),
        ("TOP", control.top.clone()),
        ("POSITIVE", control.positive.clone()),
        ("LIVE", control.live.clone()),
        ("ACTIVE", control.active.clone()),
        ("DATA", buffer.data.clone()),
        ("LEN", buffer.len.clone()),
        ("OWNER", block.owner.clone()),
        ("START", block.start.clone()),
        ("FIXED_CONTROL", names.fixed_control.clone().unwrap()),
        ("EMPTY", names.empty_byte.clone().unwrap()),
        ("INIT", names.fixed_init.clone().unwrap()),
    ];
    let mut result = None;
    for (id, function) in generator.validated.defined_functions() {
        let name = match generator.validated.alloc_leaf(id) {
            Some(AllocLeaf::FixedFinish) => "FINISH",
            Some(AllocLeaf::Fixed(AllocOperation::Alloc)) => "ALLOC",
            Some(AllocLeaf::Fixed(AllocOperation::Resize)) => "RESIZE",
            Some(AllocLeaf::Fixed(AllocOperation::Free)) => "FREE",
            _ => continue,
        };
        let c_name = generator.names.function_c_name(id);
        if name == "ALLOC" {
            let signature = generator.format_signature(id, &function.params);
            let (before, _) = signature.split_once(&format!(" {c_name}(")).unwrap();
            result = before.split(' ').next_back().map(str::to_owned);
        }
        macros.push((name, c_name.to_owned()));
    }
    let mut lines: Vec<_> = macros
        .iter()
        .map(|(name, value)| format!("#define {name} {value}"))
        .collect();
    for (c_name, name) in [
        (control.ty.as_str(), "Control"),
        (generator.alloc_c_name(AllocType::Fixed), "FixedValue"),
        (generator.alloc_c_name(AllocType::Block), "BlockValue"),
        (&result.unwrap(), "AllocResult"),
    ] {
        lines.push(format!("typedef {c_name} {name};"));
    }
    let regions: Vec<_> = names
        .sites
        .iter()
        .map(|site| format!("&{}", site.control))
        .collect();
    lines.push(format!(
        "static Control *const regions[] = {{ {} }};",
        regions.join(", ")
    ));
    lines.join("\n")
}

#[test]
fn every_operation_agrees_with_the_reference_model() {
    for profile in PROFILES {
        let c = with_generator(OPERATIONS, profile, |generator| {
            let c = generator.generate();
            format!("{c}\n{}\n{HARNESS}", bindings(generator))
        });
        // `abort` の宣言を取り込んだ後で、生成側の呼び出しだけを差し替える。
        let c = format!(
            "#include <setjmp.h>\n#include <stdbool.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n#define HOSTED {}\n#define abort harness_abort\nvoid harness_abort(void);\n{c}",
            i32::from(profile == Hosted)
        );
        check_c("fixed-operations", &c, profile, true);
    }
}

/// 補助関数は使う分だけ出力されるので、どの操作も単独で警告なく翻訳できなければなりません。
#[test]
fn each_operation_compiles_alone_and_without_library_calls() {
    // 確保を残さずに、残りの操作へ渡すブロックの型だけを用意する。
    let with_block = |operation: &str| {
        format!(
            "#[export] fn f() {{
                let mut a = alloc.fixed(8);
                match (std.Result::<alloc.Block, alloc.Error>::Err(alloc.Error::OutOfMemory())) {{
                    std.Result::Ok(b) => {{ {operation} }},
                    std.Result::Err(_) => {{}}
                }}
            }}"
        )
    };
    let alone = [
        (
            "finish",
            "#[export] fn f() { alloc.finish(alloc.fixed(8)); }".to_owned(),
        ),
        (
            "alloc",
            "#[export] fn f(n: i64) { let mut a = alloc.fixed(8); a.alloc(n); }".to_owned(),
        ),
        ("resize", with_block("let mut c = b; a.resize(&mut c, 3);")),
        ("free", with_block("a.free(b);")),
    ];
    for profile in PROFILES {
        let sources = alone
            .clone()
            .map(|(name, body)| (name, format!("import std; import alloc; {body}")));
        for (name, source) in sources.into_iter().chain([("all", OPERATIONS.to_owned())]) {
            let c = with_generator(&source, profile, |generator| generator.generate());
            let mut absent = vec!["malloc", "calloc", "realloc", "memset", "memcpy", "memmove"];
            if profile == Freestanding {
                absent.extend(["NULL", "stdlib.h", "string.h", "abort"]);
            }
            for absent in absent {
                assert!(!c.contains(absent), "{name} {absent}: {c}");
            }
            check_c(&format!("fixed-only-{name}"), &c, profile, false);
        }
    }
}
