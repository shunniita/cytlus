//! 複数ファイルの module 読み込み、探索、依存関係の解決および Program の統合を行います。

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ast::{
    BlockStatement, ConstSyntax, DeferBody, Expression, ForEachBinding, FunctionOwner, Identifier,
    Import, ModuleId, Pattern, Program, Statement, TraitRef,
};
use crate::checked_operations::CheckedOperation;
use crate::creserved::{NamePosition, classify_rejected};
use crate::diagnostic::{Diagnostic, Span};
use crate::iterator_syntax::{LocatedCandidate, ProvisionalSyntax, Replays};
use crate::lexer::Lexer;
use crate::parser::associated_paths::AssociatedPathRecovery;
use crate::parser::{IMPLICIT_STD_MODULE, Parser};
use crate::semantic::associated_paths::{self, SelfPathMatches, recover_self_paths};
use crate::source_map::SourceMap;
use crate::token::{Token, TokenType, lookup_ident};
use crate::types::TypeSyntax;
use crate::{ProgramFailure, TargetProfile};

/// module ソースの読み込みと存在確認を行うインターフェースです。
pub trait ModuleSource {
    /// root のディレクトリとファイル名を返します。仮想パスでは `/` と `\` を区切りにします。
    fn split_root_path<'p>(&self, path: &'p str) -> (&'p str, &'p str) {
        split_path(path)
    }

    /// import 先の診断に使うパスを返します。
    fn module_display_path(&self, dir: &str, file_name: &str) -> String {
        make_display_path(dir, file_name)
    }

    /// 指定されたディレクトリとファイル名からソース文字列を読み込みます。
    fn read(&self, dir: &str, file_name: &str) -> Result<String, String>;

    /// 指定されたディレクトリ内で大文字小文字を含めて完全に一致するファイルが存在するか判定します。
    fn exists_exact(&self, dir: &str, file_name: &str) -> bool;

    /// ファイルの有無を確認できなかった場合は、判別できる範囲で探索エラーを返します。
    fn try_exists_exact(&self, dir: &str, file_name: &str) -> Result<bool, String> {
        Ok(self.exists_exact(dir, file_name))
    }
}

impl<T: ModuleSource + ?Sized> ModuleSource for &T {
    fn split_root_path<'p>(&self, path: &'p str) -> (&'p str, &'p str) {
        (**self).split_root_path(path)
    }

    fn module_display_path(&self, dir: &str, file_name: &str) -> String {
        (**self).module_display_path(dir, file_name)
    }

    fn read(&self, dir: &str, file_name: &str) -> Result<String, String> {
        (**self).read(dir, file_name)
    }

    fn exists_exact(&self, dir: &str, file_name: &str) -> bool {
        (**self).exists_exact(dir, file_name)
    }

    fn try_exists_exact(&self, dir: &str, file_name: &str) -> Result<bool, String> {
        (**self).try_exists_exact(dir, file_name)
    }
}

/// ファイルシステムから module を読み込む実装です。
#[derive(Debug, Default, Clone, Copy)]
pub struct FsModuleSource;

impl ModuleSource for FsModuleSource {
    #[cfg(windows)]
    fn split_root_path<'p>(&self, path: &'p str) -> (&'p str, &'p str) {
        match path.split_at_checked(2) {
            Some((drive, name)) if is_drive_prefix(drive) && !name.contains(['/', '\\']) => {
                (drive, name)
            }
            _ => split_path(path),
        }
    }

    #[cfg(windows)]
    fn module_display_path(&self, dir: &str, file_name: &str) -> String {
        if is_drive_prefix(dir) {
            format!("{dir}{file_name}")
        } else {
            make_display_path(dir, file_name)
        }
    }

    #[cfg(unix)]
    fn split_root_path<'p>(&self, path: &'p str) -> (&'p str, &'p str) {
        match path.rsplit_once('/') {
            Some(("", file_name)) => ("/", file_name),
            Some(parts) => parts,
            None => ("", path),
        }
    }

    #[cfg(unix)]
    fn module_display_path(&self, dir: &str, file_name: &str) -> String {
        join_display_path(dir, file_name)
    }

    fn read(&self, dir: &str, file_name: &str) -> Result<String, String> {
        let path = if dir.is_empty() {
            std::path::PathBuf::from(file_name)
        } else {
            std::path::Path::new(dir).join(file_name)
        };
        std::fs::read_to_string(&path).map_err(|e| e.to_string())
    }

    fn exists_exact(&self, dir: &str, file_name: &str) -> bool {
        let dir_path = if dir.is_empty() { "." } else { dir };
        let Ok(entries) = std::fs::read_dir(dir_path) else {
            return false;
        };
        for entry in entries.flatten() {
            if entry.file_name().to_str() == Some(file_name) {
                return true;
            }
        }
        false
    }

    fn try_exists_exact(&self, dir: &str, file_name: &str) -> Result<bool, String> {
        let dir_path = if dir.is_empty() { "." } else { dir };
        let entries = std::fs::read_dir(dir_path).map_err(|error| error.to_string())?;
        for entry in entries {
            let entry = entry.map_err(|error| error.to_string())?;
            if entry.file_name().to_str() == Some(file_name) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// メモリ上に保持した仮想ファイルから module を読み込むテスト・API向けの実装です。
#[derive(Debug, Default, Clone)]
pub struct InMemoryModuleSource {
    files: BTreeMap<(String, String), String>,
}

impl InMemoryModuleSource {
    pub fn new() -> Self {
        Self::default()
    }

    /// ディレクトリとファイル名を個別に指定してファイル内容を登録します。
    pub fn add(
        &mut self,
        dir: impl Into<String>,
        file_name: impl Into<String>,
        content: impl Into<String>,
    ) {
        self.files
            .insert((dir.into(), file_name.into()), content.into());
    }

    /// パス文字列を directory 部分と file_name 部分に分割して登録します。
    pub fn add_file(&mut self, path: &str, content: impl Into<String>) {
        let (dir, file_name) = split_path(path);
        self.add(dir, file_name, content);
    }
}

impl ModuleSource for InMemoryModuleSource {
    fn read(&self, dir: &str, file_name: &str) -> Result<String, String> {
        self.files
            .get(&(dir.to_string(), file_name.to_string()))
            .cloned()
            .ok_or_else(|| {
                let display = make_display_path(dir, file_name);
                format!("module file `{display}` was not found")
            })
    }

    fn exists_exact(&self, dir: &str, file_name: &str) -> bool {
        self.files
            .contains_key(&(dir.to_string(), file_name.to_string()))
    }
}

fn is_drive_prefix(path: &str) -> bool {
    matches!(path.as_bytes(), [b'A'..=b'Z' | b'a'..=b'z', b':'])
}

/// パス文字列を directory 部分と file_name 部分に分割します。
pub fn split_path(path: &str) -> (&str, &str) {
    if let Some(idx) = path.rfind(['/', '\\']) {
        if idx == 0 {
            (&path[..1], &path[1..])
        } else if is_drive_prefix(&path[..idx]) {
            (&path[..idx + 1], &path[idx + 1..])
        } else {
            (&path[..idx], &path[idx + 1..])
        }
    } else {
        ("", path)
    }
}

/// rootの directory 部分と module ファイル名を `/` で結合した表示用パスを生成します。
pub fn make_display_path(dir: &str, file_name: &str) -> String {
    join_display_path(&dir.replace('\\', "/"), file_name)
}

fn join_display_path(dir: &str, file_name: &str) -> String {
    if dir.is_empty() {
        file_name.to_string()
    } else {
        format!("{}/{file_name}", dir.trim_end_matches('/'))
    }
}

/// Cytlus のキーワード・予約型名・明示的オーバーフロー接頭辞・C予約名であるか判定します。
fn is_reserved_module_name(name: &str) -> bool {
    !matches!(lookup_ident(name), TokenType::Ident(_))
        || matches!(name, "Unit" | "str")
        || name.starts_with("wrapping_")
        || name.starts_with("checked_")
        || name.starts_with("saturating_")
        || classify_rejected(name, NamePosition::FileScope).is_some()
}

/// module 名の構文妥当性（ASCII英字開始、英数字・アンダースコア、非予約名）を検査します。
fn validate_module_name(name: &Identifier) -> Result<(), Diagnostic> {
    let s = &name.value;
    let mut chars = s.chars();
    let is_valid_ident = match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {
            chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        _ => false,
    };
    if !is_valid_ident {
        return Err(Diagnostic::new(
            format!(
                "`{s}` is not a valid module name: module names must start with an ASCII letter and contain only ASCII letters, digits, and underscores"
            ),
            name.token.span,
        ));
    }
    if is_reserved_module_name(s) {
        return Err(Diagnostic::new(
            format!("`{s}` is a reserved name and cannot be used as a module name"),
            name.token.span,
        ));
    }
    Ok(())
}

/// 読み込みが完了したプログラムとソースマップの組です。
#[derive(Debug)]
pub struct LoadedProgram {
    pub program: Program,
    pub sources: SourceMap,
    /// This load's bundled io identity is independent of diagnostic paths.
    pub bundled_io_module: Option<ModuleId>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BundledStd {
    pub(crate) module: ModuleId,
    pub(crate) next_module: ModuleId,
    functions_referenced: bool,
}

impl BundledStd {
    pub(crate) fn omit_unused_functions(self, program: &mut Program) {
        // 関数の参照がない import によって、利用側の解析経路が変わるのを防ぐ
        if !self.functions_referenced {
            program.functions.retain(|f| f.module != self.module);
        }
    }
}

fn bundled_functions_referenced(programs: &[Program], module: ModuleId) -> bool {
    let names: HashSet<_> = programs[module.0]
        .functions
        .iter()
        .map(|function| function.name.value.as_str())
        .collect();
    programs.iter().any(|program| {
        let Some(import) = program
            .imports
            .iter()
            .find(|import| import.target_module == module)
        else {
            return false;
        };
        // 定数式からは const 関数だけを呼べるため、同梱の通常関数は本体から参照される
        program
            .functions
            .iter()
            .flat_map(|function| crate::semantic::dependency_expressions(&function.body))
            .any(|expression| {
                matches!(expression, Expression::QualifiedName { module, name }
                    if module.value == import.name.value && names.contains(name.value.as_str()))
            })
    })
}

fn type_syntax_mentions_std(ty: &TypeSyntax) -> bool {
    match ty {
        TypeSyntax::Named {
            module, arguments, ..
        } => {
            module.as_deref() == Some(IMPLICIT_STD_MODULE)
                || arguments.iter().any(type_syntax_mentions_std)
        }
        TypeSyntax::Array { element, .. }
        | TypeSyntax::Slice { element, .. }
        | TypeSyntax::Reference {
            referent: element, ..
        } => type_syntax_mentions_std(element),
        TypeSyntax::Tuple { elements, .. } => elements.iter().any(type_syntax_mentions_std),
        TypeSyntax::Function {
            parameters,
            return_type,
            ..
        } => {
            parameters.iter().any(type_syntax_mentions_std) || type_syntax_mentions_std(return_type)
        }
    }
}

fn trait_ref_mentions_std(trait_ref: &TraitRef) -> bool {
    trait_ref
        .module
        .as_ref()
        .is_some_and(|module| module.value == IMPLICIT_STD_MODULE)
}

fn pattern_mentions_std(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Wildcard(_)
        | Pattern::Binding(_)
        | Pattern::Integer { .. }
        | Pattern::IntegerRange { .. }
        | Pattern::Float { .. }
        | Pattern::Bool { .. }
        | Pattern::String { .. } => false,
        Pattern::Variant {
            type_name, payload, ..
        } => type_syntax_mentions_std(type_name) || payload.iter().any(pattern_mentions_std),
        Pattern::Struct {
            type_name, fields, ..
        } => {
            type_syntax_mentions_std(type_name)
                || fields.iter().any(|(_, field)| pattern_mentions_std(field))
        }
        Pattern::Tuple { elements, .. } | Pattern::Array { elements, .. } => {
            elements.iter().any(pattern_mentions_std)
        }
        Pattern::Or(alternatives) => alternatives.iter().any(pattern_mentions_std),
    }
}

fn param_mentions_std(parameter: &crate::ast::Parameter) -> bool {
    pattern_mentions_std(&parameter.pattern) || type_syntax_mentions_std(&parameter.param_type)
}

fn block_needs_bundled_std(block: &BlockStatement) -> bool {
    block.statements.iter().any(statement_needs_bundled_std)
}

fn statement_needs_bundled_std(statement: &Statement) -> bool {
    match statement {
        Statement::Break { .. } | Statement::Continue { .. } => false,
        Statement::Defer { body, .. } => match body {
            DeferBody::Statement(statement) => statement_needs_bundled_std(statement),
            DeferBody::Block(block) => block_needs_bundled_std(block),
        },
        Statement::Let {
            value, value_type, ..
        } => {
            value_type.as_ref().is_some_and(type_syntax_mentions_std)
                || expression_needs_bundled_std(value)
        }
        Statement::PatternLet {
            pattern,
            value_type,
            value,
            ..
        } => {
            pattern_mentions_std(pattern)
                || value_type.as_ref().is_some_and(type_syntax_mentions_std)
                || expression_needs_bundled_std(value)
        }
        Statement::LetElse {
            pattern,
            value_type,
            value,
            alternative,
            ..
        } => {
            pattern_mentions_std(pattern)
                || value_type.as_ref().is_some_and(type_syntax_mentions_std)
                || expression_needs_bundled_std(value)
                || block_needs_bundled_std(alternative)
        }
        Statement::TupleLet { value, .. } | Statement::TupleAssign { value, .. } => {
            expression_needs_bundled_std(value)
        }
        Statement::Return { return_value, .. } => return_value
            .as_ref()
            .is_some_and(expression_needs_bundled_std),
        Statement::While {
            condition, body, ..
        } => expression_needs_bundled_std(condition) || block_needs_bundled_std(body),
        Statement::For {
            initializer,
            condition,
            update,
            body,
            ..
        } => {
            initializer
                .as_deref()
                .is_some_and(statement_needs_bundled_std)
                || condition.as_ref().is_some_and(expression_needs_bundled_std)
                || update.as_deref().is_some_and(expression_needs_bundled_std)
                || block_needs_bundled_std(body)
        }
        Statement::ForEach {
            binding,
            source,
            body,
            ..
        } => {
            matches!(binding, ForEachBinding::Pattern(pattern) if pattern_mentions_std(pattern))
                || source.expressions().any(expression_needs_bundled_std)
                || block_needs_bundled_std(body)
        }
        Statement::Expression { expression, .. } => expression_needs_bundled_std(expression),
        Statement::Match {
            scrutinee, arms, ..
        } => {
            expression_needs_bundled_std(scrutinee)
                || arms.iter().any(|arm| {
                    pattern_mentions_std(&arm.pattern)
                        || arm
                            .guard
                            .as_deref()
                            .is_some_and(expression_needs_bundled_std)
                        || block_needs_bundled_std(&arm.body)
                })
        }
    }
}

fn expression_needs_bundled_std(expression: &Expression) -> bool {
    match expression {
        Expression::Identifier(_)
        | Expression::IntegerLiteral { .. }
        | Expression::FloatLiteral { .. }
        | Expression::UnitLiteral { .. }
        | Expression::Boolean { .. }
        | Expression::StringLiteral { .. } => false,
        Expression::QualifiedName { module, .. } => module.value == IMPLICIT_STD_MODULE,
        Expression::TraitFunction {
            trait_ref,
            type_arguments,
            ..
        } => {
            trait_ref_mentions_std(trait_ref) || type_arguments.iter().any(type_syntax_mentions_std)
        }
        Expression::AssociatedFunction { module, .. } => module
            .as_ref()
            .is_some_and(|module| module.value == IMPLICIT_STD_MODULE),
        Expression::StructLiteral {
            module,
            type_arguments,
            fields,
            ..
        } => {
            module
                .as_ref()
                .is_some_and(|module| module.value == IMPLICIT_STD_MODULE)
                || type_arguments.iter().any(type_syntax_mentions_std)
                || fields
                    .iter()
                    .any(|(_, value)| expression_needs_bundled_std(value))
        }
        Expression::Constructor {
            type_name,
            arguments,
            ..
        } => {
            type_syntax_mentions_std(type_name)
                || arguments.iter().any(expression_needs_bundled_std)
        }
        Expression::Call {
            function,
            type_arguments,
            arguments,
            ..
        } => {
            matches!(function.as_ref(), Expression::Identifier(id) if CheckedOperation::named(&id.value).is_some())
                || expression_needs_bundled_std(function)
                || type_arguments
                    .as_ref()
                    .is_some_and(|args| args.arguments.iter().any(type_syntax_mentions_std))
                || arguments.iter().any(expression_needs_bundled_std)
        }
        Expression::FunctionLiteral {
            params,
            return_type,
            body,
            ..
        } => {
            params.iter().any(param_mentions_std)
                || type_syntax_mentions_std(return_type)
                || block_needs_bundled_std(body)
        }
        Expression::Cast {
            operand, target, ..
        } => type_syntax_mentions_std(target) || expression_needs_bundled_std(operand),
        Expression::ValueIf {
            condition,
            consequence,
            alternative,
            ..
        } => {
            expression_needs_bundled_std(condition)
                || expression_needs_bundled_std(consequence)
                || expression_needs_bundled_std(alternative)
        }
        Expression::Infix { left, right, .. } => {
            let mut pending = vec![right.as_ref(), left.as_ref()];
            while let Some(expression) = pending.pop() {
                if let Expression::Infix { left, right, .. } = expression {
                    pending.push(right);
                    pending.push(left);
                } else if expression_needs_bundled_std(expression) {
                    return true;
                }
            }
            false
        }
        Expression::LetIn { value, body, .. }
        | Expression::Assign {
            left: value,
            value: body,
            ..
        }
        | Expression::CompoundAssign {
            left: value,
            right: body,
            ..
        }
        | Expression::IndexAccess {
            array: value,
            index: body,
            ..
        } => expression_needs_bundled_std(value) || expression_needs_bundled_std(body),
        Expression::Propagate { operand, .. }
        | Expression::ReferenceArgument { place: operand, .. }
        | Expression::MemberAccess {
            object: operand, ..
        } => expression_needs_bundled_std(operand),
        Expression::Prefix { right, .. } => {
            expression_needs_bundled_std(right.innermost_prefix_operand())
        }
        Expression::If {
            condition,
            consequence,
            alternative,
            ..
        } => {
            expression_needs_bundled_std(condition)
                || block_needs_bundled_std(consequence)
                || alternative.as_ref().is_some_and(block_needs_bundled_std)
        }
        Expression::MethodCall {
            receiver,
            arguments,
            ..
        } => {
            expression_needs_bundled_std(receiver)
                || arguments.iter().any(expression_needs_bundled_std)
        }
        Expression::TupleLiteral { elements, .. } | Expression::ArrayLiteral { elements, .. } => {
            elements.iter().any(expression_needs_bundled_std)
        }
        Expression::SliceAccess {
            array, start, end, ..
        } => {
            expression_needs_bundled_std(array)
                || expression_needs_bundled_std(start)
                || expression_needs_bundled_std(end)
        }
        Expression::Match {
            scrutinee, arms, ..
        } => {
            expression_needs_bundled_std(scrutinee)
                || arms.iter().any(|arm| {
                    pattern_mentions_std(&arm.pattern)
                        || arm
                            .guard
                            .as_deref()
                            .is_some_and(expression_needs_bundled_std)
                        || expression_needs_bundled_std(&arm.body)
                })
        }
    }
}

fn function_needs_bundled_std(function: &crate::ast::FunctionDef) -> bool {
    function.bounds.iter().flatten().any(trait_ref_mentions_std)
        || function.params.iter().any(param_mentions_std)
        || function
            .return_type
            .as_ref()
            .is_some_and(type_syntax_mentions_std)
        || block_needs_bundled_std(&function.body)
}

fn const_syntax_needs_bundled_std(syntax: &ConstSyntax) -> bool {
    syntax.constants.iter().any(|constant| {
        type_syntax_mentions_std(&constant.declared_type)
            || expression_needs_bundled_std(&constant.initializer)
    }) || syntax
        .array_length_expressions
        .values()
        .any(expression_needs_bundled_std)
}

pub(crate) fn program_needs_bundled_std(program: &Program) -> bool {
    program
        .const_syntax
        .as_ref()
        .is_some_and(const_syntax_needs_bundled_std)
        || program.functions.iter().any(function_needs_bundled_std)
        || program.extern_functions.iter().any(|decl| {
            decl.params.iter().any(param_mentions_std)
                || decl
                    .return_type
                    .as_ref()
                    .is_some_and(type_syntax_mentions_std)
        })
        || program.structs.iter().any(|def| {
            def.fields
                .iter()
                .any(|field| type_syntax_mentions_std(&field.field_type))
        })
        || program.enums.iter().any(|def| {
            def.variants
                .iter()
                .any(|variant| variant.payload.iter().any(type_syntax_mentions_std))
        })
        || program.traits.iter().any(|def| {
            def.signatures.iter().any(|sig| {
                sig.params.iter().any(param_mentions_std)
                    || sig
                        .return_type
                        .as_ref()
                        .is_some_and(type_syntax_mentions_std)
            })
        })
        || program.impls.iter().any(|def| {
            def.trait_ref.as_ref().is_some_and(trait_ref_mentions_std)
                || type_syntax_mentions_std(&def.self_type)
        })
}

struct ActiveModule {
    file_name: String,
    stem: String,
    id: ModuleId,
    user_file: bool,
    next_import: usize,
    seen_imports: HashSet<String>,
}

const BUNDLED_IO_PATH: &str = "/stdlib/io.cyt";

#[derive(Clone, Copy)]
enum ModuleInput<'a> {
    File(&'a str),
    BundledStd,
    BundledBytes,
    BundledIo(&'a str),
}

#[derive(Default)]
struct ModuleRecovery {
    paths: BTreeMap<ModuleId, ModulePathRecovery>,
    direct_imports: HashMap<(ModuleId, Span), ModuleId>,
}

struct ModulePathRecovery {
    diagnostic_offset: usize,
    paths: AssociatedPathRecovery,
}

struct Loader<'a> {
    sources: &'a dyn ModuleSource,
    root_path: &'a str,
    root_dir: &'a str,
    root_alias: Option<&'a str>,
    check_local_std: bool,
    profile: TargetProfile,
    bundled_io_source: &'a str,
    bundled_io_module: Option<ModuleId>,
    source_map: SourceMap,
    diagnostics: Vec<Diagnostic>,
    loaded_order: Vec<String>,
    programs: Vec<Program>,
    active_chain: Vec<ActiveModule>,
    bundled_std: Option<ModuleId>,
    root_import_std_span: Option<Span>,
    user_import_std_span: Option<Span>,
    std_blocked: bool,
    recovery: ModuleRecovery,
    iterator_replay: &'a Replays,
    iterator_candidates: Vec<LocatedCandidate>,
}

impl<'a> Loader<'a> {
    #[cfg(test)]
    fn new(
        root_path: &'a str,
        root_dir: &'a str,
        sources: &'a dyn ModuleSource,
        iterator_replay: &'a Replays,
    ) -> Self {
        Self::with_local_std_check(
            root_path,
            root_dir,
            sources,
            iterator_replay,
            true,
            TargetProfile::Hosted,
        )
    }

    fn with_local_std_check(
        root_path: &'a str,
        root_dir: &'a str,
        sources: &'a dyn ModuleSource,
        iterator_replay: &'a Replays,
        check_local_std: bool,
        profile: TargetProfile,
    ) -> Self {
        Self {
            sources,
            root_path,
            root_dir,
            root_alias: None,
            check_local_std,
            profile,
            bundled_io_source: include_str!("stdlib/io.cyt"),
            bundled_io_module: None,
            source_map: SourceMap::new(),
            diagnostics: Vec::new(),
            loaded_order: Vec::new(),
            programs: Vec::new(),
            active_chain: Vec::new(),
            bundled_std: None,
            root_import_std_span: None,
            user_import_std_span: None,
            std_blocked: false,
            recovery: ModuleRecovery::default(),
            iterator_replay,
            iterator_candidates: Vec::new(),
        }
    }

    fn load_root(&mut self, file_name: &str) {
        let stem = file_name.strip_suffix(".cyt").unwrap_or(file_name);
        self.load_file(ModuleInput::File(file_name), None, stem);
    }

    fn load_import(&mut self, name: &str, span: Span) -> Option<ModuleId> {
        let file_name = format!("{name}.cyt");
        let local = self.sources.try_exists_exact(self.root_dir, &file_name);
        let input = match local {
            Ok(true) => ModuleInput::File(&file_name),
            Ok(false) if name == "bytes" => ModuleInput::BundledBytes,
            Ok(false) if name == "io" && self.profile == TargetProfile::Hosted => {
                ModuleInput::BundledIo(self.bundled_io_source)
            }
            Ok(false) => {
                let path = self.sources.module_display_path(self.root_dir, &file_name);
                self.diagnostics.push(Diagnostic::new(
                    format!("module file `{path}` was not found"),
                    span,
                ));
                return None;
            }
            Err(error) => {
                let path = self.sources.module_display_path(self.root_dir, &file_name);
                self.diagnostics.push(Diagnostic::new(
                    format!("could not inspect module file `{path}`: {error}"),
                    span,
                ));
                return None;
            }
        };
        self.start_file(input, Some(span), name)
    }

    fn load_file(
        &mut self,
        input: ModuleInput<'_>,
        import_span: Option<Span>,
        display_name: &str,
    ) -> Option<ModuleId> {
        let depth = self.active_chain.len();
        let id = self.start_file(input, import_span, display_name)?;
        while self.active_chain.len() > depth {
            self.load_next_import();
        }
        Some(id)
    }

    fn start_file(
        &mut self,
        input: ModuleInput<'_>,
        import_span: Option<Span>,
        display_name: &str,
    ) -> Option<ModuleId> {
        let (file_name, file_key) = match input {
            ModuleInput::File(name) => (
                name,
                self.root_alias
                    .filter(|root| root.eq_ignore_ascii_case(name))
                    .unwrap_or(name),
            ),
            // 区切り文字を含むキーなら、rootやimportのファイル名と衝突しない。
            ModuleInput::BundledStd => ("/stdlib/std.cyt", "/stdlib/std.cyt"),
            ModuleInput::BundledBytes => ("/stdlib/bytes.cyt", "/stdlib/bytes.cyt"),
            ModuleInput::BundledIo(_) => (BUNDLED_IO_PATH, BUNDLED_IO_PATH),
        };

        // 循環 import: 現在探索中の経路に同一ファイルが存在する場合は循環として報告する
        if let Some(pos) = self
            .active_chain
            .iter()
            .position(|m| m.file_name == file_key)
        {
            let mut cycle: Vec<_> = self.active_chain[pos..]
                .iter()
                .map(|m| m.stem.clone())
                .collect();
            cycle.push(display_name.to_string());
            let msg = format!("import cycle detected: {}", cycle.join(" -> "));
            let span = import_span.unwrap_or(Span::new(0, 0));
            self.diagnostics.push(Diagnostic::new(msg, span));
            return None;
        }

        // ひし形 import: 既に読み込み済みのファイルは再読込せず既存の ModuleId を返す
        if let Some(pos) = self.loaded_order.iter().position(|f| f == file_key) {
            return Some(ModuleId(pos));
        }

        let (content, display_path) = self.read_module_source(input, import_span)?;

        let base = self.source_map.push(display_path, &content);
        let lexer = Lexer::with_base(content, base);
        let mut parser = if matches!(input, ModuleInput::BundledStd) {
            Parser::new_without_implicit_std(lexer)
        } else {
            Parser::new(lexer)
        };
        let program = self.parse_module(
            &mut parser,
            if import_span.is_none() {
                self.root_path
            } else {
                file_name
            },
            base,
        );
        let mod_id = ModuleId(self.loaded_order.len());
        self.recovery.paths.insert(
            mod_id,
            ModulePathRecovery {
                diagnostic_offset: self.diagnostics.len(),
                paths: parser.associated_path_recovery,
            },
        );
        self.diagnostics.extend(parser.diagnostics);
        if matches!(input, ModuleInput::BundledStd) {
            self.bundled_std = Some(mod_id);
        } else if matches!(input, ModuleInput::BundledIo(_)) {
            self.bundled_io_module = Some(mod_id);
        }
        self.loaded_order.push(file_name.to_string());
        self.active_chain.push(ActiveModule {
            file_name: file_name.to_string(),
            stem: display_name.to_string(),
            id: mod_id,
            user_file: matches!(input, ModuleInput::File(_)),
            next_import: 0,
            seen_imports: HashSet::new(),
        });
        self.programs.push(program);
        Some(mod_id)
    }

    /// モジュールの本文と、診断に表示するパスを返します。
    fn read_module_source(
        &mut self,
        input: ModuleInput<'_>,
        import_span: Option<Span>,
    ) -> Option<(String, String)> {
        let name = match input {
            ModuleInput::File(name) => name,
            ModuleInput::BundledIo(source) => {
                return Some((source.to_owned(), BUNDLED_IO_PATH.to_owned()));
            }
            ModuleInput::BundledStd => {
                return Some((
                    include_str!("stdlib/std.cyt").to_owned(),
                    "<cytlus:std>".to_owned(),
                ));
            }
            ModuleInput::BundledBytes => {
                return Some((
                    include_str!("stdlib/bytes.cyt").to_owned(),
                    "<cytlus:bytes>".to_owned(),
                ));
            }
        };
        let is_root = import_span.is_none();
        let display_path = if is_root {
            self.root_path.to_string()
        } else {
            self.sources.module_display_path(self.root_dir, name)
        };
        let content = match self.sources.read(self.root_dir, name) {
            Ok(content) => content,
            Err(error) => {
                let span = import_span.unwrap_or(Span::new(0, 0));
                self.diagnostics.push(Diagnostic::new(
                    format!("could not read module file `{display_path}`: {error}"),
                    span,
                ));
                return None;
            }
        };
        if is_root && !self.sources.exists_exact(self.root_dir, name) {
            self.root_alias = Some(self.sources.split_root_path(self.root_path).1);
        }
        Some((content, display_path))
    }

    fn load_next_import(&mut self) {
        let active = self.active_chain.last_mut().expect("active module exists");
        let mod_id = active.id;
        let index = active.next_import;
        let Some(import) = self.programs[mod_id.0].imports.get(index) else {
            self.active_chain.pop();
            return;
        };
        active.next_import += 1;
        let name = import.name.clone();
        let span = name.token.span;
        if !active.seen_imports.insert(name.value.clone()) {
            self.diagnostics.push(Diagnostic::new(
                format!("duplicate import `{}`", name.value),
                span,
            ));
            return;
        }
        if let Err(diagnostic) = validate_module_name(&name) {
            self.diagnostics.push(diagnostic);
            return;
        }
        if name.value == IMPLICIT_STD_MODULE {
            if active.user_file {
                self.record_import_std(mod_id, span);
            }
            return;
        }

        if let Some(target_id) = self.load_import(&name.value, span) {
            self.programs[mod_id.0].imports[index].target_module = target_id;
            self.recovery
                .direct_imports
                .insert((mod_id, span), target_id);
        }
    }

    fn record_import_std(&mut self, module: ModuleId, span: Span) {
        let slot = if module == ModuleId(0) {
            &mut self.root_import_std_span
        } else {
            &mut self.user_import_std_span
        };
        slot.get_or_insert(span);
    }

    fn std_diagnostic_span(&self) -> Span {
        self.root_import_std_span
            .or(self.user_import_std_span)
            .unwrap_or(Span::new(0, 0))
    }

    fn enforce_local_std_reservation(&mut self) {
        if !self.check_local_std || self.loaded_order.is_empty() {
            return;
        }
        let file_name = "std.cyt";
        let span = self.std_diagnostic_span();
        let path = self.sources.module_display_path(self.root_dir, file_name);
        match self.sources.try_exists_exact(self.root_dir, file_name) {
            Ok(true) => {
                self.std_blocked = true;
                self.diagnostics.push(Diagnostic::new(
                    format!(
                        "module name `std` is reserved and cannot be defined by local file `{path}`"
                    ),
                    span,
                ));
            }
            Err(error) => {
                self.std_blocked = true;
                self.diagnostics.push(Diagnostic::new(
                    format!("could not inspect module file `{path}`: {error}"),
                    span,
                ));
            }
            Ok(false) => {}
        }
    }

    fn attach_bundled_std_if_needed(&mut self) -> Option<BundledStd> {
        if self.std_blocked || !self.programs.iter().any(program_needs_bundled_std) {
            return None;
        }
        let span = self.std_diagnostic_span();
        let module = self.load_file(ModuleInput::BundledStd, Some(span), IMPLICIT_STD_MODULE)?;
        for mod_idx in 0..module.0 {
            let mod_id = ModuleId(mod_idx);
            let imports = &mut self.programs[mod_idx].imports;
            let direct_span = if let Some(import) = imports
                .iter_mut()
                .find(|import| import.name.value == IMPLICIT_STD_MODULE)
            {
                import.target_module = module;
                import.name.token.span
            } else {
                let synthetic = Span::new(0, 0);
                imports.push(Import {
                    name: Identifier {
                        token: Token {
                            token_type: TokenType::Ident(IMPLICIT_STD_MODULE.to_owned()),
                            literal: IMPLICIT_STD_MODULE.to_owned(),
                            span: synthetic,
                        },
                        value: IMPLICIT_STD_MODULE.to_owned(),
                    },
                    module: mod_id,
                    target_module: module,
                });
                synthetic
            };
            self.recovery
                .direct_imports
                .insert((mod_id, direct_span), module);
        }
        Some(BundledStd {
            module,
            next_module: ModuleId(self.programs.len()),
            functions_referenced: bundled_functions_referenced(&self.programs, module),
        })
    }

    fn parse_module(&mut self, parser: &mut Parser, file_name: &str, base: usize) -> Program {
        let (program, candidates) =
            parser.parse_with_iterator_replay(base, self.iterator_replay.get(file_name));
        self.iterator_candidates.extend(
            candidates
                .into_iter()
                .map(|candidate| LocatedCandidate::new(file_name, base, candidate)),
        );
        program
    }

    fn load_syntax(
        &mut self,
        root_file_name: &str,
    ) -> (LoadedProgram, Option<BundledStd>, SelfPathMatches) {
        self.load_root(root_file_name);
        self.enforce_local_std_reservation();
        let bundled_std = self.attach_bundled_std_if_needed();
        let program = merge_programs(std::mem::take(&mut self.programs));
        let recovery = std::mem::take(&mut self.recovery);
        let matches = recover_self_paths(
            &program,
            recovery
                .paths
                .iter()
                .map(|(&module, path)| (module, path.diagnostic_offset, &path.paths)),
            &recovery.direct_imports,
            &mut self.diagnostics,
        );
        let mut program = program;
        // 解決に失敗した import の初期値 ModuleId(0) を root への参照として扱わない。
        program.imports.retain(|import| {
            recovery
                .direct_imports
                .contains_key(&(import.module, import.name.token.span))
        });
        if self.source_map.files().is_empty() {
            self.source_map.push(self.root_path, "");
        }
        self.diagnostics.sort_by_key(|d| d.span.start);
        let mut loaded = LoadedProgram {
            program,
            sources: std::mem::take(&mut self.source_map),
            bundled_io_module: self.bundled_io_module,
        };
        loaded.sources.bundled_io_module = loaded.bundled_io_module;
        (loaded, bundled_std, matches)
    }
}

/// root_path を起点として module 依存グラフを深さ優先で読み込み、1つの Program にマージします。
pub fn load_program(
    root_path: &str,
    sources: &dyn ModuleSource,
) -> Result<LoadedProgram, ProgramFailure> {
    let (loaded, _) = load_for_compilation(root_path, sources)?;
    Ok(loaded)
}

pub(crate) fn load_for_compilation(
    root_path: &str,
    sources: &dyn ModuleSource,
) -> Result<(LoadedProgram, Option<BundledStd>), ProgramFailure> {
    crate::iterator_syntax::resolve_modules(root_path, sources, TargetProfile::Hosted)
}

#[cfg(test)]
fn load_with_recovery(
    root_path: &str,
    sources: &dyn ModuleSource,
) -> Result<(LoadedProgram, Option<BundledStd>, SelfPathMatches), ProgramFailure> {
    let (root_dir, root_file_name) = sources.split_root_path(root_path);
    let replay = Replays::new();
    let mut loader = Loader::new(root_path, root_dir, sources, &replay);
    let (loaded, bundled_std, matches) = loader.load_syntax(root_file_name);
    if !loader.diagnostics.is_empty() {
        return Err(ProgramFailure {
            sources: loaded.sources,
            diagnostics: loader.diagnostics,
        });
    }
    Ok((loaded, bundled_std, matches))
}

pub(crate) fn resolve_with_test_io(
    root_path: &str,
    sources: &dyn ModuleSource,
    profile: TargetProfile,
    io_source: &str,
) -> Result<(LoadedProgram, Option<BundledStd>), ProgramFailure> {
    crate::iterator_syntax::resolve_syntax(|replay| {
        load_provisional_iterators_with_check(
            root_path,
            sources,
            replay,
            true,
            profile,
            Some(io_source),
        )
    })
}

#[doc(hidden)]
pub fn load_program_with_test_io(
    root_path: &str,
    sources: &dyn ModuleSource,
    profile: TargetProfile,
    io_source: &str,
) -> Result<LoadedProgram, ProgramFailure> {
    resolve_with_test_io(root_path, sources, profile, io_source).map(|(loaded, _)| loaded)
}

#[doc(hidden)]
pub fn compile_program_with_test_io(
    root_path: &str,
    sources: &dyn ModuleSource,
    profile: TargetProfile,
    io_source: &str,
) -> Result<String, ProgramFailure> {
    let (loaded, std) = resolve_with_test_io(root_path, sources, profile, io_source)?;
    crate::compile_loaded(loaded, std, profile, true)
}

pub(crate) fn load_provisional_iterators(
    root_path: &str,
    sources: &dyn ModuleSource,
    replay: &Replays,
    profile: TargetProfile,
) -> ProvisionalSyntax {
    load_provisional_iterators_with_check(root_path, sources, replay, true, profile, None)
}

pub(crate) fn load_provisional_iterators_without_local_std_check(
    root_path: &str,
    sources: &dyn ModuleSource,
    replay: &Replays,
    profile: TargetProfile,
) -> ProvisionalSyntax {
    load_provisional_iterators_with_check(root_path, sources, replay, false, profile, None)
}

fn load_provisional_iterators_with_check(
    root_path: &str,
    sources: &dyn ModuleSource,
    replay: &Replays,
    check_local_std: bool,
    profile: TargetProfile,
    bundled_io_source: Option<&str>,
) -> ProvisionalSyntax {
    let (root_dir, root_file_name) = sources.split_root_path(root_path);
    let mut loader = Loader::with_local_std_check(
        root_path,
        root_dir,
        sources,
        replay,
        check_local_std,
        profile,
    );
    if let Some(source) = bundled_io_source {
        loader.bundled_io_source = source;
    }
    let (mut loaded, bundled_std, matches) = loader.load_syntax(root_file_name);
    if loader.diagnostics.is_empty() || !loader.iterator_candidates.is_empty() {
        associated_paths::classify(&mut loaded.program, &matches);
    }
    ProvisionalSyntax {
        loaded,
        bundled_std,
        diagnostics: loader.diagnostics,
        candidates: loader.iterator_candidates,
    }
}

#[cfg(test)]
pub(crate) fn load_with_associated_paths(
    root_path: &str,
    sources: &dyn ModuleSource,
) -> Result<(LoadedProgram, SelfPathMatches), ProgramFailure> {
    let (loaded, _, matches) = load_with_recovery(root_path, sources)?;
    Ok((loaded, matches))
}

fn merge_programs(programs: Vec<Program>) -> Program {
    let mut merged_functions = Vec::new();
    let mut merged_extern_functions = Vec::new();
    let mut merged_extern_types = Vec::new();
    let mut merged_structs = Vec::new();
    let mut merged_enums = Vec::new();
    let mut merged_imports = Vec::new();
    let mut merged_traits = Vec::new();
    let mut merged_impls = Vec::new();
    let mut merged_const_syntax: Option<ConstSyntax> = None;

    for (idx, prog) in programs.into_iter().enumerate() {
        let mod_id = ModuleId(idx);
        if let Some(syntax) = prog.const_syntax {
            let merged = merged_const_syntax.get_or_insert_with(ConstSyntax::default);
            for mut constant in syntax.constants {
                constant.module = mod_id;
                merged.constants.push(constant);
            }
            merged
                .array_length_expressions
                .extend(syntax.array_length_expressions);
            merged.const_functions.extend(syntax.const_functions);
        }
        for mut f in prog.functions {
            f.module = mod_id;
            if let FunctionOwner::Impl(id) = &mut f.owner {
                id.0 += merged_impls.len();
            }
            merged_functions.push(f);
        }
        for mut ext in prog.extern_functions {
            ext.module = mod_id;
            merged_extern_functions.push(ext);
        }
        for mut ext in prog.extern_types {
            ext.module = mod_id;
            merged_extern_types.push(ext);
        }
        for mut s in prog.structs {
            s.module = mod_id;
            merged_structs.push(s);
        }
        for mut e in prog.enums {
            e.module = mod_id;
            merged_enums.push(e);
        }
        for mut imp in prog.imports {
            imp.module = mod_id;
            merged_imports.push(imp);
        }
        for mut definition in prog.traits {
            definition.module = mod_id;
            merged_traits.push(definition);
        }
        for mut definition in prog.impls {
            definition.module = mod_id;
            merged_impls.push(definition);
        }
    }

    Program {
        const_syntax: merged_const_syntax,
        imports: merged_imports,
        functions: merged_functions,
        extern_functions: merged_extern_functions,
        extern_types: merged_extern_types,
        structs: merged_structs,
        enums: merged_enums,
        traits: merged_traits,
        impls: merged_impls,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TargetProfile;
    use crate::ast::{ForEachBinding, Import, Pattern, Statement};

    #[test]
    fn bundled_io_identity_depends_on_input_origin_in_each_load() {
        let mut sources = InMemoryModuleSource::new();
        let root = "/stdlib/main.cyt";
        let io = "pub fn ping() -> i32 { return 7; }";
        sources.add_file(root, "import io; fn main() -> i32 { return io.ping(); }");
        sources.add_file("/stdlib/IO.cyt", "invalid");
        let load = |path, files: &InMemoryModuleSource| {
            load_program_with_test_io(path, files, TargetProfile::Hosted, io).unwrap()
        };
        let bundled = load(root, &sources);
        assert_eq!(bundled.bundled_io_module, Some(ModuleId(1)));
        assert_eq!(bundled.program.functions[1].module, ModuleId(1));
        assert_eq!(bundled.sources.files()[1].display_path, "/stdlib/io.cyt");

        sources.add_file("/stdlib/io.cyt", io);
        let local = load(root, &sources);
        assert_eq!(local.sources.files()[1].display_path, "/stdlib/io.cyt");
        assert_eq!(local.program.functions[1].module, ModuleId(1));
        assert_eq!(local.bundled_io_module, None);
        let memory = load("/stdlib/io.cyt", &sources);
        assert_eq!(memory.sources.files()[0].display_path, "/stdlib/io.cyt");
        assert_eq!(memory.bundled_io_module, None);
    }

    #[test]
    fn io_lookup_and_read_failures_do_not_select_bundled_io() {
        struct FailingIo {
            lookup_error: bool,
        }
        impl ModuleSource for FailingIo {
            fn read(&self, _: &str, name: &str) -> Result<String, String> {
                match name {
                    "main.cyt" => Ok("import io; fn main() {}".into()),
                    "io.cyt" if !self.lookup_error => Err("read failed".into()),
                    _ => panic!("unexpected read of {name}"),
                }
            }

            fn exists_exact(&self, _: &str, name: &str) -> bool {
                matches!(name, "main.cyt" | "io.cyt")
            }

            fn try_exists_exact(&self, dir: &str, name: &str) -> Result<bool, String> {
                if name == "io.cyt" && self.lookup_error {
                    return Err("lookup failed".into());
                }
                Ok(self.exists_exact(dir, name))
            }
        }
        for (lookup_error, expected) in [
            (
                true,
                "could not inspect module file `io.cyt`: lookup failed",
            ),
            (false, "could not read module file `io.cyt`: read failed"),
        ] {
            let sources = FailingIo { lookup_error };
            let candidate = load_program_with_test_io(
                "main.cyt",
                &sources,
                TargetProfile::Hosted,
                "pub fn ping() {}",
            );
            for failure in [candidate, load_program("main.cyt", &sources)] {
                let failure = failure.unwrap_err();
                assert_eq!(failure.diagnostics.len(), 1);
                assert_eq!(failure.diagnostics[0].message, expected);
                assert_eq!(failure.sources.files().len(), 1);
            }
        }
    }

    #[test]
    fn opaque_type_declarations_load_across_modules() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            "import handles; extern \"C\" type Root; fn main() {}",
        );
        sources.add_file("handles.cyt", "extern \"C\" type Child;");
        let loaded = load_for_compilation("main.cyt", &sources).unwrap().0;
        assert_eq!(loaded.program.functions.len(), 1);
        assert_eq!(loaded.program.extern_types.len(), 2);
        for (declaration, (name, path, module)) in loaded.program.extern_types.iter().zip([
            ("Root", "main.cyt", ModuleId(0)),
            ("Child", "handles.cyt", ModuleId(1)),
        ]) {
            assert_eq!(declaration.module, module);
            assert_eq!(declaration.name.value, name);
            let (file, span) = loaded.sources.locate(declaration.span);
            assert!(file.display_path.ends_with(path));
            assert_eq!(
                &file.source[span.start..span.end],
                format!("extern \"C\" type {name};")
            );
            let (_, span) = loaded.sources.locate(declaration.name.token.span);
            assert_eq!(&file.source[span.start..span.end], name);
            let (_, span) = loaded.sources.locate(declaration.token.span);
            assert_eq!(&file.source[span.start..span.end], "extern");
        }
    }

    #[test]
    fn bundled_std_source_keeps_legacy_enum_prefix() {
        assert!(include_bytes!("stdlib/std.cyt").starts_with(
            b"pub enum Option<T> { None, Some(T) }\n\
pub enum Result<T, E> { Ok(T), Err(E) }\n"
        ));
    }

    #[test]
    fn bundled_std_survives_iterator_reload() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            "import std;
             struct Cursor {}
             impl Cursor {
                 fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); }
             }
             fn main() -> i32 {
                 let mut cursor = Cursor {};
                 for _ in cursor {}
                 return std.min::<i32>(1, 2);
             }",
        );

        let (loaded, bundled) = load_for_compilation("main.cyt", &sources).unwrap();
        let bundled = bundled.unwrap().module;
        let std_file = &loaded.sources.files()[bundled.0];
        assert_eq!(std_file.display_path, "<cytlus:std>");
        assert_eq!(std_file.source, include_str!("stdlib/std.cyt"));
        assert_eq!(
            Import::resolve(&loaded.program.imports, ModuleId(0), "std"),
            Some(bundled)
        );
        assert_eq!(loaded.program.enums.len(), 2);
        for (def, name) in loaded.program.enums.iter().zip(["Option", "Result"]) {
            let (file, span) = loaded.sources.locate(def.name.token.span);
            assert_eq!(def.module, bundled);
            assert_eq!(file, std_file);
            assert_eq!(&file.source[span.start..span.end], name);
        }
        let main = loaded
            .program
            .functions
            .iter()
            .find(|f| f.name.value == "main")
            .unwrap();
        assert!(matches!(
            &main.body.statements[1],
            Statement::ForEach { binding: ForEachBinding::Pattern(pattern), .. }
                if matches!(pattern.as_ref(), Pattern::Wildcard(_))
        ));

        crate::compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    }

    #[test]
    fn std_usage_scanner_finds_every_syntactic_mention() {
        let needs = |source: &str| {
            let mut parser = Parser::new(Lexer::new(source.to_owned()));
            let program = parser.parse_program();
            assert!(
                parser.diagnostics.is_empty(),
                "{source}: {:?}",
                parser.diagnostics
            );
            program_needs_bundled_std(&program)
        };
        for source in [
            "fn f(x: std.Option<i32>) {}",
            "fn f() -> [std.Option<i32>; 2] { return f(); }",
            "fn f(x: (i32, &std.Option<i32>)) {}",
            "fn f(x: fn(i32) -> std.Option<i32>) {}",
            "struct S { x: std.Option<i32> }",
            "enum E { A(std.Result<i32, bool>) }",
            "extern \"C\" fn f(x: i32) -> std.Option<i32>;",
            "trait T { fn f(p: Self) -> std.Option<i32>; }",
            "struct S {} impl S { fn f(s: Self) -> std.Option<i32> { return f(s); } }",
            "const N: i32 = std.min::<i32>(1, 2);",
            "struct S { x: [i32; std.min::<i32>(1, 2)] }",
            "fn f() { let x: std.Option<i32> = g(); }",
            "fn f() { let x = std.Option::<i32>::None(); }",
            "fn f(x: i32) { match (x) { std.Option::Some(n) => {} } }",
            "fn f() { let x = checked_add(1, 2); }",
            "fn f() { let g = fn() -> i32 { return std.min::<i32>(1, 2); }; }",
            "fn f() { defer g(std.min::<i32>(1, 2)); }",
            "fn f<T: std.Copy>(x: T) {}",
        ] {
            assert!(needs(source), "{source}");
        }
        for source in [
            "fn main() {}",
            "import std; fn main() {}",
            "fn f() { let x = wrapping_add(1, 2); let std_like = 1; }",
            "struct S { std: i32 }",
        ] {
            assert!(!needs(source), "{source}");
        }

        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", "import std; fn main() {}");
        let (loaded, bundled) = load_for_compilation("main.cyt", &sources).unwrap();
        assert!(bundled.is_none());
        assert_eq!(loaded.sources.files().len(), 1);
    }

    #[test]
    fn bundled_std_respects_exact_local_imports() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("dir/main.cyt", "import std; fn main() {}");
        let load =
            |sources: &InMemoryModuleSource| load_for_compilation("dir/main.cyt", sources).unwrap();

        let (unused, unused_bundled) = load(&sources);
        assert!(unused_bundled.is_none());
        assert!(unused.program.imports.is_empty());

        sources.add_file(
            "dir/main.cyt",
            "fn main() { let _ = std.Option::<i32>::None(); }",
        );
        let (fallback, bundled) = load(&sources);
        let bundled_id = bundled.unwrap().module;
        assert_eq!(
            fallback.sources.files()[bundled_id.0].source,
            include_str!("stdlib/std.cyt")
        );

        sources.add_file("dir/Std.cyt", "pub enum WrongCase { Item }");
        let (mismatch, bundled) = load(&sources);
        assert_eq!(bundled.unwrap().module, bundled_id);
        assert_eq!(mismatch.sources, fallback.sources);

        sources.add_file("dir/std.cyt", "pub enum Local { Item }");
        let failure = load_for_compilation("dir/main.cyt", &sources)
            .expect_err("exact local std.cyt must be rejected as reserved");
        assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
        assert_eq!(
            failure.diagnostics[0].message,
            "module name `std` is reserved and cannot be defined by local file `dir/std.cyt`"
        );
    }

    #[test]
    fn bundled_std_keeps_bytes_import_transitive() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            include_str!("../tests/std_core_functions/compat/bytes_only.cyt"),
        );
        let (loaded, bundled) = load_for_compilation("main.cyt", &sources).unwrap();
        let bytes = Import::resolve(&loaded.program.imports, ModuleId(0), "bytes").unwrap();
        let std = bundled.unwrap().module;
        assert_eq!(
            loaded.sources.files()[std.0].source,
            include_str!("stdlib/std.cyt")
        );
        assert_eq!(
            Import::resolve(&loaded.program.imports, bytes, "std"),
            Some(std)
        );
        assert_eq!(
            Import::resolve(&loaded.program.imports, ModuleId(0), "std"),
            Some(std)
        );

        crate::compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap();
    }

    #[test]
    fn deep_imports_preserve_depth_first_order_and_cycle_diagnostics() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import layer0; import shared;");
        for index in 0..512 {
            let next = if index == 511 {
                "shared".to_owned()
            } else {
                format!("layer{}", index + 1)
            };
            sources.add_file(&format!("layer{index}.cyt"), format!("import {next};"));
        }
        sources.add_file("shared.cyt", "");

        let loaded = load_program("root.cyt", &sources).unwrap();
        let files = loaded.sources.files();
        assert_eq!(files.len(), 514);
        assert_eq!(files[0].display_path, "root.cyt");
        for (index, file) in files[1..513].iter().enumerate() {
            assert_eq!(file.display_path, format!("layer{index}.cyt"));
        }
        assert_eq!(files[513].display_path, "shared.cyt");
        assert_eq!(
            Import::resolve(&loaded.program.imports, ModuleId(0), "shared"),
            Some(ModuleId(513))
        );

        sources.add_file("shared.cyt", "import layer510;");
        let failure = load_program("root.cyt", &sources).unwrap_err();
        let [diagnostic] = failure.diagnostics.as_slice() else {
            panic!("expected one cycle diagnostic: {:?}", failure.diagnostics);
        };
        assert_eq!(
            diagnostic.message,
            "import cycle detected: layer510 -> layer511 -> shared -> layer510"
        );
        let (file, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(file.display_path, "shared.cyt");
        assert_eq!(&file.source[span.start..span.end], "layer510");
    }

    #[test]
    fn recovery_records_only_resolved_direct_imports_with_real_module_ids() {
        struct UnreadableImport(InMemoryModuleSource);
        impl ModuleSource for UnreadableImport {
            fn read(&self, dir: &str, file_name: &str) -> Result<String, String> {
                if file_name == "unreadable.cyt" {
                    return Err("fixture read error".to_owned());
                }
                self.0.read(dir, file_name)
            }

            fn exists_exact(&self, dir: &str, file_name: &str) -> bool {
                self.0.exists_exact(dir, file_name)
            }
        }

        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            "
            import support; import missing; import support; import _invalid; import unreadable;
            struct P {}
            impl P { fn f(p: Self) {} }
            trait Mark { fn mark(p: Self); }
            impl Mark for missing.P { fn mark(p: Self) { Self::f(p); } }
        ",
        );
        sources.add_file(
            "support.cyt",
            "
            import root;
            pub struct P {}
            impl P { pub fn f(p: Self) { Self::f(p); let = ; } }
        ",
        );
        sources.add_file("unreadable.cyt", "");
        let sources = UnreadableImport(sources);
        let replay = Replays::new();
        let mut loader = Loader::new("root.cyt", "", &sources, &replay);
        assert_eq!(
            loader.load_file(ModuleInput::File("root.cyt"), None, "root"),
            Some(ModuleId(0))
        );
        let recovery = loader.recovery;
        let root = &loader.programs[0];
        let support = &loader.programs[1];
        assert_eq!(root.structs[0].name.value, "P");
        assert_eq!(support.structs[0].name.value, "P");
        assert_eq!(root.imports[1].name.value, "missing");
        assert_eq!(root.imports[1].target_module, ModuleId(0));
        assert_eq!(
            recovery.direct_imports,
            HashMap::from([((ModuleId(0), root.imports[0].name.token.span), ModuleId(1))])
        );
        assert_eq!(
            recovery.paths.keys().copied().collect::<Vec<_>>(),
            [ModuleId(0), ModuleId(1)]
        );
        let root_recovery = &recovery.paths[&ModuleId(0)];
        let support_recovery = &recovery.paths[&ModuleId(1)];
        assert_eq!(
            root_recovery.paths.function_headers[0].name,
            root.functions[0].name
        );
        let root_call = &root_recovery.paths.self_calls[0];
        let root_target = &root_recovery.paths.impl_headers[root_call.owner.0].target;
        assert!(
            matches!(root_target, crate::types::TypeSyntax::Named { name, module: Some(module), .. }
            if name == "P" && module == "missing")
        );
        assert!(support.functions.is_empty());
        assert_eq!(support_recovery.paths.function_headers[0].name.value, "f");
        for module in [root_recovery, support_recovery] {
            let call = &module.paths.self_calls[0];
            let diagnostic = &loader.diagnostics[module.diagnostic_offset + call.diagnostic_index];
            assert_eq!(diagnostic.message, "`Self` can only be used as a type here");
            assert!(diagnostic.span.end <= call.member.token.span.start);
        }
        for message in [
            "was not found",
            "import cycle detected",
            "duplicate import",
            "is not a valid module name",
            "fixture read error",
        ] {
            assert!(
                loader
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.message.contains(message)),
                "{message}: {:?}",
                loader.diagnostics
            );
        }
    }

    #[test]
    fn type_and_trait_impl_members_keep_their_owners_after_loading() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            "import support; struct Root {} impl Root { fn root(x: Self) {} }
             trait Mark { fn mark(x: Self); } impl Mark for i32 { fn mark(x: Self) {} }",
        );
        sources.add_file(
            "support.cyt",
            "trait Read { fn read(x: Self); } impl Read for i32 { fn read(x: Self) {} }
             enum State { Item } impl State { fn state(x: Self) {} }",
        );
        let program = load_program("main.cyt", &sources).unwrap().program;
        assert_eq!(program.imports[0].target_module, ModuleId(1));
        assert_eq!(program.functions.len(), 4);
        for (index, (function, (module, is_trait, written))) in program
            .functions
            .iter()
            .zip([
                (0, false, "Root"),
                (0, true, "i32"),
                (1, true, "i32"),
                (1, false, "State"),
            ])
            .enumerate()
        {
            let id = crate::ast::ImplId(index);
            let implementation = &program.impls[id.0];
            assert_eq!(function.owner, FunctionOwner::Impl(id));
            assert_eq!(function.module, ModuleId(module));
            assert_eq!(implementation.module, function.module);
            assert_eq!(implementation.trait_ref.is_some(), is_trait);
            assert!(
                matches!(&implementation.self_type, crate::types::TypeSyntax::Named { name, .. } if name == written)
            );
        }
    }

    #[test]
    fn trait_and_impl_modules_and_owner_ids_follow_merge_order() {
        use crate::ast::ImplId;

        let root = "trait Score {} impl Score for i32 { fn score() {} }\n\
                    impl Score for bool { fn score() {} } fn main() {}";
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", root);
        let single = load_program("main.cyt", &sources).unwrap().program;
        assert_eq!(single.functions[0].owner, FunctionOwner::Impl(ImplId(0)));
        assert_eq!(single.functions[1].owner, FunctionOwner::Impl(ImplId(1)));
        sources.add_file("main.cyt", format!("import support;\n{root}"));
        sources.add_file(
            "support.cyt",
            "trait Score {} impl Score for i32 { fn score() {} }",
        );
        let merged = load_program("main.cyt", &sources).unwrap().program;
        assert_eq!(
            merged.traits.iter().map(|d| d.module).collect::<Vec<_>>(),
            [ModuleId(0), ModuleId(1)]
        );
        assert_eq!(
            merged.impls.iter().map(|d| d.module).collect::<Vec<_>>(),
            [ModuleId(0), ModuleId(0), ModuleId(1)]
        );
        assert_eq!(
            merged
                .functions
                .iter()
                .map(|f| (f.module, f.owner))
                .collect::<Vec<_>>(),
            [
                (ModuleId(0), FunctionOwner::Impl(ImplId(0))),
                (ModuleId(0), FunctionOwner::Impl(ImplId(1))),
                (ModuleId(0), FunctionOwner::TopLevel),
                (ModuleId(1), FunctionOwner::Impl(ImplId(2))),
            ]
        );
        for function in &merged.functions {
            if let FunctionOwner::Impl(id) = function.owner {
                let implementation = &merged.impls[id.0];
                assert_eq!(implementation.module, function.module);
                assert_eq!(
                    implementation.trait_ref.as_ref().unwrap().name.value,
                    "Score"
                );
            }
        }
    }

    #[test]
    fn const_syntax_preserves_defining_modules_and_source_fragments() {
        let root = "import left; import right; import legacy;\nfn main() {}";
        let left = "// 日本語\npub const EXPORTED: i32 = hidden;\nconst hidden: i32 = 2;\npub const fn count() -> i32 { return hidden; }\nstruct Buffer { bytes: [u8; (hidden + 1)] }";
        let right = "import left;\nconst hidden: i32 = 4;\nconst RESULT: i32 = left::count();\nconst fn count() -> i32 { return hidden; }\nstruct Buffer { bytes: [u8; (hidden + 1)] }";
        let legacy = "pub fn old() {} struct Old { bytes: [u8; 300u8] }";
        let mut sources = InMemoryModuleSource::new();
        for (name, source) in [
            ("main.cyt", root),
            ("left.cyt", left),
            ("right.cyt", right),
            ("legacy.cyt", legacy),
        ] {
            sources.add_file(name, source);
        }
        let loaded = load_program("main.cyt", &sources).unwrap();
        let syntax = loaded.program.const_syntax.as_ref().unwrap();
        assert_eq!(syntax.constants.len(), 4);
        assert_eq!(syntax.const_functions.len(), 2);
        assert_eq!(syntax.array_length_expressions.len(), 2);
        assert_eq!(syntax.constants[0].name.value, "EXPORTED");
        assert!(syntax.constants[0].public.is_some());
        assert_eq!(syntax.constants[1].name.value, "hidden");
        assert_eq!(syntax.constants[2].name.value, "hidden");
        assert!(syntax.constants[1..].iter().all(|def| def.public.is_none()));

        for (idx, file) in loaded.sources.files().iter().enumerate() {
            let mut parser = Parser::new(Lexer::with_base(file.source.clone(), file.base));
            let expected = parser.parse_program();
            assert!(parser.diagnostics.is_empty());
            if let Some(expected) = expected.const_syntax {
                let actual: Vec<_> = syntax
                    .constants
                    .iter()
                    .filter(|def| def.module == ModuleId(idx))
                    .collect();
                assert_eq!(actual.len(), expected.constants.len());
                for (actual, mut expected) in actual.into_iter().zip(expected.constants) {
                    expected.module = ModuleId(idx);
                    assert_eq!(actual, &expected);
                }
                for (key, expression) in expected.array_length_expressions {
                    assert_eq!(syntax.array_length_expressions.get(&key), Some(&expression));
                    let (found, local) = loaded.sources.locate(Span::new(key.0, key.1));
                    assert_eq!(found.display_path, file.display_path);
                    assert_eq!(&found.source[local.start..local.end], "(hidden + 1)");
                }
                for (key, marker) in expected.const_functions {
                    assert_eq!(syntax.const_functions.get(&key), Some(&marker));
                }
            }
        }
        let public = syntax.constants[0].public.unwrap();
        assert_eq!(
            crate::diagnostic::source_position(
                left,
                "left.cyt",
                Span::new(
                    public.start - loaded.sources.files()[1].base,
                    public.end - loaded.sources.files()[1].base
                )
            ),
            "left.cyt:2:1"
        );
        assert_eq!(loaded.program.functions[1].name.value, "count");
        assert_eq!(loaded.program.functions[1].module, ModuleId(1));
        assert!(loaded.program.functions[1].public.is_some());
    }

    #[test]
    fn const_syntax_is_optional_and_single_file_loading_matches_parsing() {
        for source in [
            "fn main() { let const = 1; } struct Old { bytes: [u8; 300u8] }",
            "const N: i32 = 2; const fn n() -> i32 { return N; } struct New { bytes: [u8; (N)] }",
            "const fn n() -> i32 { return 2; }",
            "struct New { bytes: [u8; (2)] }",
        ] {
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("main.cyt", source);
            let loaded = load_program("main.cyt", &sources).unwrap();
            let mut parser = Parser::new(Lexer::new(source.to_owned()));
            let parsed = parser.parse_program();
            assert!(parser.diagnostics.is_empty());
            assert_eq!(loaded.program, parsed);
        }
    }

    #[test]
    fn const_syntax_reaches_shared_preparation_in_both_apis() {
        for source in [
            "const N: i32 = 2; fn main() {}",
            "const fn n() -> i32 { return 2; } fn main() {}",
            "struct New { bytes: [u8; (2)] } fn main() {}",
        ] {
            for profile in [
                crate::TargetProfile::Hosted,
                crate::TargetProfile::Freestanding,
            ] {
                let single = crate::compile_with_profile(
                    crate::CompileInput {
                        source_name: "main.cyt",
                        source,
                    },
                    profile,
                )
                .unwrap();
                let mut sources = InMemoryModuleSource::new();
                sources.add_file("main.cyt", source);
                let modules = crate::compile_program("main.cyt", &sources, profile).unwrap();
                assert_eq!(modules, single);
                sources.add_file("main.cyt", "import helper; fn main() {}");
                sources.add_file("helper.cyt", source.replace("fn main()", "fn unused()"));
                let imported = crate::compile_program("main.cyt", &sources, profile).unwrap();
                assert!(!imported.is_empty());
            }
        }
    }

    #[test]
    fn malformed_imported_const_reports_only_loading_diagnostics() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", "import broken; const N: i32 = 1; fn main() {}");
        let broken = "// 日本語\npub const BAD: = 2;";
        sources.add_file("broken.cyt", broken);
        let failed =
            crate::compile_program("main.cyt", &sources, crate::TargetProfile::Hosted).unwrap_err();
        assert!(!failed.diagnostics.is_empty());
        for diagnostic in &failed.diagnostics {
            assert_ne!(
                diagnostic.message,
                "compile-time functions are not yet implemented"
            );
            assert_eq!(
                failed.sources.locate(diagnostic.span).0.display_path,
                "broken.cyt"
            );
        }
    }

    #[test]
    fn split_path_cases() {
        assert_eq!(split_path(r"C:\root.cyt"), (r"C:\", "root.cyt"));
        assert_eq!(split_path("C:root.cyt"), ("", "C:root.cyt"));
        assert_eq!(split_path("C:/a/root.cyt"), ("C:/a", "root.cyt"));
        assert_eq!(split_path("/root.cyt"), ("/", "root.cyt"));
        assert_eq!(split_path("root.cyt"), ("", "root.cyt"));
        assert_eq!(split_path("dir/root.cyt"), ("dir", "root.cyt"));
    }

    #[cfg(windows)]
    #[test]
    fn filesystem_drive_relative_imports_stay_on_the_root_drive() {
        let (dir, root) = FsModuleSource.split_root_path("q:main.cyt");
        assert_eq!(root, "main.cyt");
        assert_eq!(
            std::path::Path::new(dir).join("std.cyt"),
            std::path::Path::new("q:std.cyt")
        );
        assert_eq!(
            FsModuleSource.module_display_path(dir, "std.cyt"),
            "q:std.cyt"
        );
    }
}
