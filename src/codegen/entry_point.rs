use super::CodeGenerator;
use crate::entry_point::{EntryPointPlan, LimitsNameGuard};
use crate::types::FunctionId;
use std::fmt::Write;

impl CodeGenerator<'_> {
    pub(super) fn emit_entry_prelude(&mut self, uses_c_int: bool) -> bool {
        if uses_c_int {
            self.emit("#include <stddef.h>");
        }
        let names = match &self.entry_plan {
            Some(
                EntryPointPlan::FreestandingLimits { names }
                | EntryPointPlan::HostedLibrary { names }
                | EntryPointPlan::HostedUnit { names, .. }
                | EntryPointPlan::HostedI32 { names, .. },
            ) => Some(names),
            None | Some(EntryPointPlan::None) => None,
        };
        let directives = names
            .map(|names| guard_directives(&names.guards))
            .unwrap_or_default();
        if uses_c_int
            || !directives.is_empty()
            || matches!(self.entry_plan, Some(EntryPointPlan::HostedI32 { .. }))
        {
            self.emit("#include <limits.h>");
        }
        for directive in &directives {
            self.emit(directive);
        }
        !directives.is_empty()
    }

    pub(super) fn emit_entry_startup(&mut self) {
        let startup = match &self.entry_plan {
            Some(EntryPointPlan::HostedUnit { function, .. }) => {
                let body = self.names.function_c_name(*function);
                format!("int main(void) {{\n    {body}();\n    return 0;\n}}")
            }
            Some(EntryPointPlan::HostedI32 { function, .. }) => {
                let body = self.names.function_c_name(*function);
                let result = self
                    .names
                    .entry_result_name()
                    .expect("i32 entry result name");
                format!(
                    r#"int main(void) {{
    i32 {result} = {body}();
#if INT_MIN > INT32_MIN
    if ({result} < INT_MIN) {{ return EXIT_FAILURE; }}
#endif
#if INT_MAX < INT32_MAX
    if ({result} > INT_MAX) {{ return EXIT_FAILURE; }}
#endif
    return (int){result};
}}"#
                )
            }
            None
            | Some(
                EntryPointPlan::None
                | EntryPointPlan::FreestandingLimits { .. }
                | EntryPointPlan::HostedLibrary { .. },
            ) => return,
        };
        self.emit(&startup);
        self.emit("");
    }

    pub(super) fn is_entry_body(&self, id: FunctionId) -> bool {
        match &self.entry_plan {
            Some(
                EntryPointPlan::HostedUnit { function, .. }
                | EntryPointPlan::HostedI32 { function, .. },
            ) => *function == id,
            None
            | Some(
                EntryPointPlan::None
                | EntryPointPlan::FreestandingLimits { .. }
                | EntryPointPlan::HostedLibrary { .. },
            ) => false,
        }
    }
}

fn guard_directives(guards: &[LimitsNameGuard]) -> Vec<String> {
    let mut directives = Vec::new();
    for (index, guard) in guards.iter().enumerate() {
        let condition = if index == 0 { "if" } else { "elif" };
        directives.push(format!("#{condition} defined({})", guard.name));
        let (line, source) = directive_origin(&guard.location);
        directives.push(format!(
            "#line {line} \"{}\"",
            escape_directive_text(source)
        ));
        directives.push(format!(
            "#error \"fixed C name `{}` conflicts with <limits.h> at {}\"",
            guard.name,
            escape_directive_text(&guard.location),
        ));
    }
    if !guards.is_empty() {
        directives.push("#else".to_string());
    }
    directives
}

fn directive_origin(location: &str) -> (u32, &str) {
    let fallback = (1, "cytlus-entry-source");
    let Some((source_line, column)) = location.rsplit_once(':') else {
        return fallback;
    };
    let Some((source, line)) = source_line.rsplit_once(':') else {
        return fallback;
    };
    let Ok(line) = line.parse::<u32>() else {
        return fallback;
    };
    // C99以降の#lineは1から2147483647まで。元の位置は#error側にも保持する
    if !(1..=i32::MAX as u32).contains(&line)
        || !column.parse::<usize>().is_ok_and(|column| column > 0)
    {
        return fallback;
    }
    (line, source)
}

fn escape_directive_text(text: &str) -> String {
    let mut escaped = String::new();
    for character in text.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '?' => escaped.push_str("\\?"),
            control if control.is_control() => {
                // #lineのファイル名にも使うため、数値エスケープを表示用の文字列にする。
                for byte in control.encode_utf8(&mut [0; 4]).bytes() {
                    write!(escaped, "\\\\{byte:03o}").unwrap();
                }
            }
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests;
