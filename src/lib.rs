pub mod ast;
mod checked_operations;
mod cmacros;
mod cnames;
pub mod codegen;
mod creserved;
pub mod diagnostic;
mod entry_point;
mod export_buffers;
mod io_format;
mod io_input;
mod iterator_syntax;
pub mod lexer;
pub mod modules;
pub mod numeric;
pub mod parser;
pub mod reachability;
mod semantic;
pub mod source_map;
#[cfg(test)]
mod stdlib_tests;
mod struct_graph;
#[cfg(test)]
#[path = "../tests/iterator_for/run_c.rs"]
mod test_c_runner;
pub mod token;
mod trait_paths;
pub mod types;
pub mod validated;

use codegen::CodeGenerator;
use diagnostic::Diagnostic;
use entry_point::plan_entry_point;
use lexer::Lexer;
use parser::Parser;
use semantic::associated_paths;
use source_map::SourceMap;
use validated::analyze_program_with_sources;

/// コンパイル対象の入力。
///
/// ソース名は入力そのものの属性なので、コンパイルオプションとは分けて保持します。
/// `Span` はソース名を持たないため、診断の表示時に呼び出し側がこの名前を供給します。
pub struct CompileInput<'a> {
    pub source_name: &'a str,
    pub source: &'a str,
}

/// コンパイル失敗の結果。
///
/// 診断集合を、それが生じた入力のソース名へ束縛します。呼び出し側が
/// 別経路で保持する名前を表示に混ぜられないよう、名前の受け渡しはこの型を経由する
/// 一本の経路に限定します。
#[derive(Debug)]
pub struct CompileFailure<'a> {
    pub source_name: &'a str,
    pub diagnostics: Vec<Diagnostic>,
}

/// 複数ファイルのコンパイル失敗の結果。
#[derive(Debug)]
pub struct ProgramFailure {
    pub sources: SourceMap,
    pub diagnostics: Vec<Diagnostic>,
}

/// 同じ検証済みプログラムから得たCソースと公開Cヘッダー。
#[derive(Debug)]
pub struct ProgramWithHeader {
    pub c: String,
    pub header: String,
}

/// 生成Cの対象環境。公開コンパイルAPIのhostedはrootの起動署名と必要な固定C名を検査し、intを返す起動関数を生成します。
/// freestandingは起動方法を対象環境へ委ねます。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetProfile {
    Hosted,
    Freestanding,
}

/// Cytlus ソースを hosted 向けの C ソースへ変換します。
pub fn compile<'a>(input: CompileInput<'a>) -> Result<String, CompileFailure<'a>> {
    compile_with_profile(input, TargetProfile::Hosted)
}

/// root_path と ModuleSource を起点として複数ファイルをコンパイルし、C ソースへ変換します。
pub fn compile_program(
    root_path: &str,
    sources: &dyn modules::ModuleSource,
    profile: TargetProfile,
) -> Result<String, ProgramFailure> {
    let (loaded, bundled_std) = iterator_syntax::resolve_modules(root_path, sources, profile)?;
    compile_loaded(loaded, bundled_std, profile, true)
}

/// 公開関数のCヘッダーとCソースを返します。ファイルへの書き込みは行いません。
pub fn compile_program_with_header(
    root_path: &str,
    sources: &dyn modules::ModuleSource,
    profile: TargetProfile,
) -> Result<ProgramWithHeader, ProgramFailure> {
    let (loaded, bundled_std) = iterator_syntax::resolve_modules(root_path, sources, profile)?;
    compile_loaded_with(loaded, bundled_std, profile, true, |generator| {
        let header = generator.generate_export_header();
        ProgramWithHeader {
            c: generator.generate(),
            header,
        }
    })
}

fn compile_loaded(
    loaded: modules::LoadedProgram,
    bundled_std: Option<modules::BundledStd>,
    profile: TargetProfile,
    module_input: bool,
) -> Result<String, ProgramFailure> {
    compile_loaded_with(loaded, bundled_std, profile, module_input, |generator| {
        generator.generate()
    })
}

/// Inspect the checked source IDs without exposing a generator for placeholder bodies.
#[doc(hidden)]
pub fn inspect_test_io(
    loaded: &modules::LoadedProgram,
) -> Result<(Vec<Option<validated::IoLeaf>>, reachability::KeepSet), Vec<Diagnostic>> {
    // The test loader reserves std and resolves its import, but drops BundledStd.
    let checked = ast::Import::resolve(&loaded.program.imports, ast::ModuleId(0), "std").map(
        |standard_module| checked_operations::CheckedOperations {
            standard_module,
            helper_module: None,
        },
    );
    let validated =
        analyze_program_with_sources(&loaded.program, checked, None, Some(&loaded.sources), None)?;
    let leaves = (0..validated.function_count())
        .map(|index| validated.io_leaf(types::FunctionId(index)))
        .collect();
    Ok((leaves, reachability::KeepSet::compute(&validated)))
}

fn attach_helpers(
    loaded: &mut modules::LoadedProgram,
    std: modules::BundledStd,
) -> (
    checked_operations::CheckedOperations,
    io_format::SharedFormats,
) {
    std.omit_unused_functions(&mut loaded.program);
    synthesize_helpers(loaded, std)
}

fn synthesize_helpers(
    loaded: &mut modules::LoadedProgram,
    std: modules::BundledStd,
) -> (
    checked_operations::CheckedOperations,
    io_format::SharedFormats,
) {
    io_input::add_input_declarations(loaded);
    let checked = checked_operations::attach(loaded, std);
    let formats = io_format::attach(loaded, std, checked);
    (checked, formats.into())
}

fn compile_loaded_with<T>(
    mut loaded: modules::LoadedProgram,
    bundled_std: Option<modules::BundledStd>,
    profile: TargetProfile,
    module_input: bool,
    render: impl FnOnce(&mut CodeGenerator<'_>) -> T,
) -> Result<T, ProgramFailure> {
    let (checked, formats) = bundled_std
        .map(|std| attach_helpers(&mut loaded, std))
        .unzip();

    let locate = |span| {
        let (file, local) = loaded.sources.locate(span);
        diagnostic::source_position(&file.source, &file.display_path, local)
    };
    let validated = match analyze_program_with_sources(
        &loaded.program,
        checked,
        Some(&locate),
        Some(&loaded.sources),
        formats.as_ref(),
    ) {
        Ok(validated) => validated,
        Err(diagnostics) => {
            return Err(ProgramFailure {
                sources: loaded.sources,
                diagnostics,
            });
        }
    };

    // The flag is set where the entry point used to keep every declaration: the CLI condition
    // (`cli_keeps_all_non_functions`), or a single-source input with no instances, callables or
    // impls. The second clause is wider than the CLI's, so `KeepSet::compute` cannot decide it.
    let keep_all_non_functions = reachability::KeepSet::cli_keeps_all_non_functions(&validated)
        || (!module_input
            && !validated.has_instances()
            && !validated.has_callables()
            && validated.program().impls.is_empty());
    let keep_set = reachability::KeepSet::compute_for_entry(&validated, keep_all_non_functions);
    let plan = match plan_entry_point(&validated, profile, &keep_set, &locate) {
        Ok(plan) => plan,
        Err(diagnostics) => {
            return Err(ProgramFailure {
                sources: loaded.sources,
                diagnostics,
            });
        }
    };
    let unsupported = export_buffers::unsupported_parameters(&validated);
    if !unsupported.is_empty() {
        return Err(ProgramFailure {
            sources: loaded.sources,
            diagnostics: unsupported,
        });
    }
    let mut generator = CodeGenerator::with_entry_plan(&validated, profile, plan, keep_set);
    let format_module = formats.as_ref().and_then(|calls| calls.helper_module);
    if let Some(id) = generator.unlowered_io_leaf(format_module) {
        let validated::FunctionDeclaration::Defined(function) = validated.function(id) else {
            unreachable!("io leaves are defined functions");
        };
        let span = function.name.token.span;
        return Err(ProgramFailure {
            sources: loaded.sources,
            diagnostics: vec![Diagnostic::new(
                "internal error: bundled io leaf cannot be lowered",
                span,
            )],
        });
    }
    Ok(render(&mut generator))
}

/// Cytlus ソースを指定した対象環境向けの C ソースへ変換します。
///
/// 診断が1件でもある場合はコード生成を行いません。不完全なASTから
/// コードを生成すると、Cコンパイラ側で無関係な二次エラーが出て原因が埋もれるためです。
pub fn compile_with_profile<'a>(
    input: CompileInput<'a>,
    profile: TargetProfile,
) -> Result<String, CompileFailure<'a>> {
    let source_name = input.source_name;
    iterator_syntax::resolve_single(input, profile)
        .and_then(|(loaded, bundled_std)| {
            let module_input = !loaded.program.imports.is_empty();
            compile_loaded(loaded, bundled_std, profile, module_input)
        })
        .map_err(|failure| CompileFailure {
            source_name,
            diagnostics: failure.diagnostics,
        })
}

fn recover_single_syntax(
    program: &ast::Program,
    parser: &mut Parser,
) -> associated_paths::SelfPathMatches {
    let matches = associated_paths::recover_self_paths(
        program,
        [(ast::ModuleId(0), 0, &parser.associated_path_recovery)],
        &Default::default(),
        &mut parser.diagnostics,
    );
    // 先読みの字句診断は構文診断より先に記録され得る。同位置では検出順を保つ。
    parser.diagnostics.sort_by_key(|d| d.span.start);
    matches
}
