// Turns a frozen pre-change C baseline into the output the current rules must produce:
// every function the baseline defined externally becomes `static` unless it is public, and
// the functions and helpers the new reachability drops are removed.

fn declared_name(declaration: &str) -> Option<&str> {
    let first = declaration.lines().next()?;
    let open = first.find('(')?;
    let head = &first[..open];
    let start = head
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .map_or(0, |i| i + 1);
    (start < head.len()).then(|| &head[start..])
}

fn is_declaration_of_ours(unit: &str) -> bool {
    !["typedef", "extern", "#", "//"]
        .iter()
        .any(|prefix| unit.starts_with(prefix))
}

/// The name of a prototype, definition or `static` helper unit; `None` for types and externs.
fn unit_name(unit: &str) -> Option<&str> {
    let unit = unit
        .strip_prefix("static inline ")
        .or_else(|| unit.strip_prefix("static "))
        .unwrap_or(unit);
    if is_declaration_of_ours(unit) {
        declared_name(unit)
    } else {
        None
    }
}

pub struct Linkage {
    /// Functions that keep external linkage: the root `main` and `#[export]` functions.
    pub public: &'static [&'static str],
    /// Functions and helpers the new rules no longer emit, each with its prototype.
    pub dropped: &'static [&'static str],
    /// Further drops in the freestanding profile only.
    pub dropped_freestanding: &'static [&'static str],
}

pub fn with_internal_linkage(
    baseline_units: &[&str],
    linkage: &Linkage,
    freestanding: bool,
) -> Vec<String> {
    let dropped: Vec<&str> = linkage
        .dropped
        .iter()
        .chain(linkage.dropped_freestanding.iter().filter(|_| freestanding))
        .copied()
        .collect();
    for name in &dropped {
        assert!(
            baseline_units
                .iter()
                .any(|unit| unit_name(unit) == Some(name)),
            "the baseline has no unit named {name}"
        );
    }
    baseline_units
        .iter()
        .filter(|unit| unit_name(unit).is_none_or(|name| !dropped.contains(&name)))
        .map(|unit| match unit_name(unit) {
            // The freestanding trap handler is declared here and defined by the C program.
            Some(name)
                if !unit.starts_with("static")
                    && name != "cytlus_trap_handler"
                    && !linkage.public.contains(&name) =>
            {
                format!("static {unit}")
            }
            _ => (*unit).to_owned(),
        })
        .collect()
}

/// Per module case: what the frozen baseline keeps public and what the new rules drop.
pub fn linkage_of(case: &str) -> Linkage {
    type Names = &'static [&'static str];
    let (public, dropped, dropped_freestanding): (Names, Names, Names) = match case {
        "c_name_corner_cases" => (&["main", "ping"], &[], &[]),
        "c_name_global_clash" => (&["main", "clash_func"], &[], &[]),
        "export_called_from_c_only" => (&["cytlus_c_only"], &[], &[]),
        "export_from_c_main" => (&["main", "cytlus_root_compute", "cytlus_lib_add"], &[], &[]),
        "unused_library_code" | "unused_declarations_helpers" => (
            &["main"],
            &[
                "external",
                "checked",
                "compare",
                "index",
                "divide",
                "cytlus_trap",
                "cytlus_checked_add_i32",
                "cytlus_float_div_f64",
                "cytlus_str_eq",
                "cytlus_str_at_i64",
            ],
            &["cytlus_trap_handler"],
        ),
        _ => (&["main"], &[], &[]),
    };
    Linkage {
        public,
        dropped,
        dropped_freestanding,
    }
}
