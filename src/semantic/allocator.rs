use super::*;
use crate::ast::Import;
use crate::types::{AllocLeaf, AllocOperation, AllocType};
use evaluation::{CallOperand, TypedOperand};
use io::{import_span, plain_enum, unique};
use typing::{Expectation, TypeResult, TypingContext, TypingOwner};

mod access;
pub(super) use access::{read_only_quantity, record_buffer_access};

pub(super) const INCONSISTENT: &str = "internal error: inconsistent bundled alloc declarations";

/// 確保元の型と、その値を得る関数・`alloc`・`resize`・`free` の本体。
#[derive(Debug, Clone, PartialEq)]
struct AllocSource {
    ty: StructId,
    create: FunctionId,
    operations: [FunctionId; 3],
}

impl AllocSource {
    fn operation(&self, id: FunctionId) -> Option<AllocOperation> {
        use AllocOperation::{Alloc, Free, Resize};
        let index = self.operations.iter().position(|&known| known == id)?;
        Some([Alloc, Resize, Free][index])
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct AllocBindings {
    module: ModuleId,
    pub(super) allocator: traits::TraitId,
    pub(super) error: EnumId,
    pub(super) block: StructId,
    fixed: AllocSource,
    finish: FunctionId,
    /// freestanding では宣言ごと読み込まれない。
    heap: Option<AllocSource>,
}

/// 1つの固定領域。汎用関数の具体化をまたいで、元の呼び出し位置と要素型の組ごとに1つです。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FixedSite {
    pub(crate) module: ModuleId,
    pub(crate) source: Span,
    /// `array.fixed::<T>` が返す `Source<T>`。要素型と1対1に対応する。`alloc.fixed` では `None`。
    pub(crate) owner: Option<StructId>,
    pub(crate) capacity: u64,
}

pub(super) fn type_fixed_call(
    call: Span,
    callee: FunctionId,
    signature: &FunctionSignature,
    argument: &Expression,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let span = argument.span();
    let capacities = &cx.globals.constants.capacities;
    // 値がない位置は、容量または外側の定数式として診断済み。
    let Some(&Some(capacity)) = capacities.get(&(span.start, span.end)) else {
        return TypeResult::Poisoned;
    };
    let expectation = match argument {
        Expression::IntegerLiteral { .. } => Expectation::Value(&signature.params[0].ty),
        _ => Expectation::AnyValue,
    };
    let Some(ty) = typing::resolve_value(argument, expectation, cx) else {
        return TypeResult::Poisoned;
    };
    let owner = match &signature.return_type {
        ResolvedType::Struct(id) if cx.globals.array_type(*id).is_some() => Some(*id),
        _ => None,
    };
    if let Some(id) = owner
        && owned_array::region_exceeds_limit(id, capacity, cx.globals)
    {
        cx.diagnostics.push(object_size_diagnostic(span));
        return TypeResult::Poisoned;
    }
    if let TypingOwner::Body(body) = cx.owner {
        let site = FixedSite {
            module: cx.current_module,
            source: call,
            owner,
            capacity,
        };
        cx.body_analyses
            .get_mut(body)
            .fixed_sites
            .insert(call, site);
    }
    let operand = CallOperand::Value(TypedOperand { span, ty });
    typing::finish_typed_call(call, Some(callee), signature, vec![operand], cx)
}

pub(super) fn invalid_bindings(program: &Program, module: ModuleId) -> Diagnostic {
    Diagnostic::new(INCONSISTENT, import_span(program, module))
}

/// 同梱モジュールの外から所有型の内部に触れる操作なら、診断して `true` を返します。
pub(super) fn report_internal_use(
    id: StructId,
    operation: &str,
    span: Span,
    cx: &mut TypingContext<'_>,
) -> bool {
    let Some(alloc) = &cx.globals.alloc else {
        return false;
    };
    if alloc.module == cx.current_module {
        return false;
    }
    let permitted = if id == alloc.block {
        "obtain it from an allocator's `alloc` and use it with `resize` and `free`"
    } else if id == alloc.fixed.ty {
        "obtain it from `alloc.fixed` and use it with `alloc`, `resize`, `free`, and `alloc.finish`"
    } else if alloc.heap.as_ref().is_some_and(|heap| id == heap.ty) {
        "obtain it from `alloc.heap` and use it with `alloc`, `resize`, and `free`"
    } else {
        return false;
    };
    let name = &cx.globals.structs[id.0].name;
    cx.report(format!("`alloc.{name}` {operation}; {permitted}"), span);
    true
}

impl AllocBindings {
    pub(super) fn has_heap(&self) -> bool {
        self.heap.is_some()
    }

    pub(super) fn leaf(&self, id: FunctionId) -> Option<AllocLeaf> {
        if id == self.fixed.create {
            Some(AllocLeaf::FixedInit)
        } else if id == self.finish {
            Some(AllocLeaf::FixedFinish)
        } else if let Some(operation) = self.fixed.operation(id) {
            Some(AllocLeaf::Fixed(operation))
        } else {
            let heap = self.heap.as_ref()?;
            if id == heap.create {
                Some(AllocLeaf::HeapCreate)
            } else {
                heap.operation(id).map(AllocLeaf::Heap)
            }
        }
    }

    pub(super) fn owned_type(&self, id: StructId) -> Option<AllocType> {
        if id == self.block {
            Some(AllocType::Block)
        } else if id == self.fixed.ty {
            Some(AllocType::Fixed)
        } else {
            (id == self.heap.as_ref()?.ty).then_some(AllocType::Heap)
        }
    }

    pub(super) fn creates_fixed(&self, id: FunctionId) -> bool {
        self.fixed.create == id
    }

    /// 宣言上は空の構造体なので、生成する表現が必ず占めるバイト数を返します。
    pub(super) fn size_lower_bound(&self, id: StructId) -> u64 {
        // 長さと先頭位置に8バイトずつ、ポインター2つに最低1バイトずつ。
        if id == self.block { 18 } else { 1 }
    }

    pub(super) fn resolve(
        program: &Program,
        globals: &ResolvedGlobals,
        module: ModuleId,
    ) -> Option<Self> {
        let value = |ty| ParameterType {
            ty,
            passing: ParameterPassing::Value,
        };
        let mutable = |ty| ParameterType {
            ty,
            passing: ParameterPassing::Reference(ReferenceAccess::Mutable),
        };
        let structure = |name: &str| {
            let definition = unique(
                program
                    .structs
                    .iter()
                    .filter(|s| s.module == module && s.name.value == name),
            )?;
            let id = unique(
                globals
                    .struct_names
                    .iter()
                    .filter(|((m, n), _)| *m == module && n == name)
                    .map(|(_, id)| *id),
            )?;
            (definition.type_parameters.is_empty()
                && definition.fields.is_empty()
                && definition.move_span.is_some()
                && definition.repr_c.is_none()
                && globals.is_struct_public(id))
            .then_some(id)
        };
        let size = || value(primitive_type("i64").expect("i64 is a primitive type"));
        let block = structure("Block")?;
        let error = plain_enum(program, globals, module, "Error", &["OutOfMemory"])?;
        let std = Import::resolve(&program.imports, module, "std")?;
        let result = |ok| io::result_of(globals, std, ok, error).map(ResolvedType::Enum);
        let allocated = result(ResolvedType::Struct(block))?;
        let resized = result(ResolvedType::Unit)?;
        let operations = |receiver: &ResolvedType| {
            let block = ResolvedType::Struct(block);
            [
                ("alloc", vec![size()], allocated.clone()),
                (
                    "resize",
                    vec![mutable(block.clone()), size()],
                    resized.clone(),
                ),
                ("free", vec![value(block)], ResolvedType::Unit),
            ]
            .map(|(name, rest, return_type)| {
                let params = std::iter::once(mutable(receiver.clone()))
                    .chain(rest)
                    .collect();
                (
                    name,
                    FunctionSignature {
                        params,
                        return_type,
                    },
                )
            })
        };
        let function = |name: &str, params: Vec<ParameterType>, return_type: ResolvedType| {
            let (index, function) =
                unique(program.functions.iter().enumerate().filter(|(_, f)| {
                    f.module == module && f.owner == FunctionOwner::TopLevel && f.name.value == name
                }))?;
            let id = FunctionId(index);
            (function.public.is_some()
                && function.export.is_none()
                && function.callback.is_none()
                && function.type_parameters.is_empty()
                && globals
                    .function_names
                    .iter()
                    .any(|(_, registered)| *registered == id)
                && *globals.signatures.get(index)?
                    == FunctionSignature {
                        params,
                        return_type,
                    })
            .then_some(id)
        };
        let source = |ty: StructId, create: &str, params: Vec<ParameterType>| {
            let receiver = ResolvedType::Struct(ty);
            let create = function(create, params, receiver.clone())?;
            // 利用者の実装は同じ型にも書けるため、impl 表ではなく同梱元の本体から探す。
            let operation = |(name, expected): (&str, FunctionSignature)| {
                unique(
                    program
                        .functions
                        .iter()
                        .zip(&globals.signatures)
                        .enumerate()
                        .filter(|(_, (f, signature))| {
                            f.module == module
                                && f.name.value == name
                                && matches!(f.owner, FunctionOwner::Impl(_))
                                && signature.params.first().is_some_and(|p| p.ty == receiver)
                        }),
                )
                .and_then(|(index, (_, signature))| {
                    (*signature == expected).then_some(FunctionId(index))
                })
            };
            let [alloc, resize, free] = operations(&receiver).map(operation);
            Some(AllocSource {
                ty,
                create,
                operations: [alloc?, resize?, free?],
            })
        };
        let fixed = structure("Fixed")?;
        let has_heap = program
            .structs
            .iter()
            .map(|s| (s.module, &s.name))
            .chain(program.functions.iter().map(|f| (f.module, &f.name)))
            .any(|(m, name)| m == module && matches!(name.value.as_str(), "Heap" | "heap"));
        let heap = if has_heap {
            Some(source(structure("Heap")?, "heap", Vec::new())?)
        } else {
            None
        };
        unique(
            program
                .traits
                .iter()
                .filter(|t| t.module == module && t.name.value == "Allocator"),
        )?;
        let receiver = ResolvedType::Struct(fixed);
        let allocator =
            globals
                .traits
                .allocator_trait(module, &receiver, &operations(&receiver))?;
        let mut implementations = program.impls.iter().filter(|i| i.module == module);
        let conforming = implementations.clone().count() == 1 + usize::from(has_heap)
            && implementations.all(|i| {
                i.trait_ref
                    .as_ref()
                    .is_some_and(|t| t.module.is_none() && t.name.value == "Allocator")
            });
        conforming.then_some(Self {
            module,
            allocator,
            error,
            block,
            fixed: source(fixed, "fixed", vec![size()])?,
            finish: function("finish", vec![value(receiver)], ResolvedType::Unit)?,
            heap,
        })
    }
}

#[cfg(test)]
mod tests;
