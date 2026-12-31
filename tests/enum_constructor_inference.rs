use harness::{Fixtures, PROFILES, compile_both, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("enum_constructor_inference");

/// 構築子に明示した型引数を取り除き、取り除いた数と返します。関数の型引数は残します。
fn omit(source: &str) -> (String, usize) {
    let mut kept = String::new();
    let mut rest = source;
    let mut removed = 0;
    while let Some(start) = rest.find("::<") {
        let mut depth = 0;
        let length = rest[start + 2..]
            .find(|c| {
                depth += match c {
                    '<' => 1,
                    '>' => -1,
                    _ => 0,
                };
                depth == 0
            })
            .unwrap()
            + 3;
        let after = &rest[start + length..];
        let constructor = after.starts_with("::") && after[2..].starts_with(char::is_uppercase);
        kept += &rest[..if constructor { start } else { start + length }];
        removed += usize::from(constructor);
        rest = after;
    }
    (kept + rest, removed)
}

#[test]
fn omitting_the_type_arguments_does_not_change_the_generated_c() {
    let read = |name: &str| {
        let path = FIXTURES.fixtures().join("explicit").join(name);
        std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
    };
    let (entry, library) = (read("entry.cyt"), read("lib.cyt"));
    let ((short_entry, removed), (short_library, more)) = (omit(&entry), omit(&library));
    assert_eq!((removed, more), (46, 2));
    let run = FIXTURES.run_directory("without-arguments");
    for (profile, name) in PROFILES {
        let c = |label: &str, entry: &str, library: &str| {
            let files = [("main.cyt", entry), ("lib.cyt", library)];
            compile_both(&run.join(label).join(name), &files, profile)
                .unwrap_or_else(|(_, rendered)| panic!("{label} {name}: {rendered}"))
        };
        assert_eq!(
            c("omitted", &short_entry, &short_library),
            c("explicit", &entry, &library)
        );
    }
}

#[test]
fn the_guides_do_not_require_type_arguments_in_constructors() {
    let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs");
    for (document, outdated) in [
        ("GENERIC_TYPES.md", "型引数はすべて明示し"),
        ("GENERIC_TYPES.md", "型引数を省略した構築は"),
        (
            "GENERIC_FUNCTIONS.md",
            "struct・enumの構築には引き続き全型引数",
        ),
        ("STD.md", "`std.Option::<T>::None()` では引き続き"),
        ("LANGUAGE_SPEC.md", "型引数の省略や推論はありません"),
        ("LANGUAGE_SPEC.md", "struct・enumの構築とトレイト関数"),
        ("LANGUAGE_SPEC.md", "構築は型引数付きの`std.Option::<T>"),
    ] {
        let text = std::fs::read_to_string(docs.join(document)).unwrap();
        assert!(!text.contains(outdated), "{document}: {outdated}");
        assert!(text.contains("#構築での型引数の省略"), "{document}");
    }
}

suites! {
    explicit_constructors_fix_the_results_that_omission_must_keep: "explicit",
    omitted_constructors_run_with_the_expected_types: "omitted",
}
