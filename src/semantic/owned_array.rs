use super::*;
mod elements;
use crate::ast::Import;
use crate::types::{ArrayLeaf, ArrayType};
use generic_types::{ConcreteOrigin, InstanceKey, NamedTypeDeclId};
use io::{import_span, unique};
use traits::BuiltinBound;
use typing::TypingContext;

pub(super) use elements::{Locator, violations};

pub(super) const INCONSISTENT: &str = "internal error: inconsistent bundled array declarations";

/// 宣言を照合する、同梱モジュールの操作です。
#[derive(Debug, Clone, Copy, PartialEq)]
enum Operation {
    /// 生成時に本体を差し替える。
    Leaf(ArrayLeaf),
    Reserve,
    Push,
    Pop,
    Clear,
}

/// 操作の名前と、モジュールの外へ公開するかどうかです。
const OPERATIONS: [(Operation, &str, bool); 13] = [
    (Operation::Leaf(ArrayLeaf::Fixed), "fixed", true),
    (Operation::Leaf(ArrayLeaf::Heap), "heap", true),
    (Operation::Leaf(ArrayLeaf::Finish), "finish", true),
    (Operation::Leaf(ArrayLeaf::Create), "create", true),
    (Operation::Leaf(ArrayLeaf::Check), "check", false),
    (Operation::Leaf(ArrayLeaf::Resize), "resize", false),
    (Operation::Leaf(ArrayLeaf::Append), "append", false),
    (Operation::Leaf(ArrayLeaf::Truncate), "truncate", false),
    (Operation::Leaf(ArrayLeaf::Free), "free", true),
    (Operation::Reserve, "reserve", true),
    (Operation::Push, "push", true),
    (Operation::Pop, "pop", true),
    (Operation::Clear, "clear", true),
];

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ArrayBindings {
    pub(super) module: ModuleId,
    std: ModuleId,
    source: NamedTypeDeclId,
    array: NamedTypeDeclId,
    /// freestanding では `heap` が宣言ごと読み込まれない。
    operations: Vec<(Operation, FunctionId)>,
}

pub(super) fn invalid_bindings(program: &Program, module: ModuleId) -> Diagnostic {
    Diagnostic::new(INCONSISTENT, import_span(program, module))
}

/// 同梱モジュールの外から2つの型の内部に触れる操作なら、診断して `true` を返します。
pub(super) fn report_internal_use(
    id: StructId,
    operation: &str,
    span: Span,
    cx: &mut TypingContext<'_>,
) -> bool {
    let outside = |bindings: &ArrayBindings| bindings.module != cx.current_module;
    if !cx.globals.array.as_ref().is_some_and(outside) || cx.globals.array_type(id).is_none() {
        return false;
    }
    // 要素型を書くと、汎用関数の具体化ごとに文面が変わって同じ誤りが重複する。
    let name = &cx.globals.structs[id.0].name;
    cx.report(
        format!("`array.{name}` {operation}; use the operations of `array`"),
        span,
    );
    true
}

/// 固定領域の要素の列が、同じ長さの固定長配列の大きさの上限を超えるかを返します。
///
/// 要素型が型仮引数に依存する間は判定せず、具体化した本体で判定します。
pub(super) fn region_exceeds_limit(
    source: StructId,
    capacity: u64,
    globals: &ResolvedGlobals,
) -> bool {
    let (Some((_, element)), Some(sizes)) = (
        globals.array_type(source),
        &globals.source_types.fixed_element_sizes,
    ) else {
        return false;
    };
    let region = ResolvedType::Array {
        element: Box::new(element.clone()),
        length: capacity,
    };
    !globals.depends_on_type_parameter(element)
        && !sizes.exceeded(element)
        && sizes.exceeded(&region)
}

impl ResolvedGlobals {
    /// 同梱の配列モジュールの型なら、種類と要素型を返します。
    ///
    /// 汎用関数の宣言を検査するときは、型仮引数が要素型になります。
    pub(super) fn array_type(&self, id: StructId) -> Option<(ArrayType, &ResolvedType)> {
        self.array
            .as_ref()?
            .classify(self.struct_origins.get(id.0)?)
    }

    fn array_struct(
        &self,
        declaration: NamedTypeDeclId,
        element: &ResolvedType,
    ) -> Option<ResolvedType> {
        let index = self.struct_origins.iter().position(|origin| {
            origin.declaration == declaration && origin.arguments == std::slice::from_ref(element)
        })?;
        Some(ResolvedType::Struct(StructId(index)))
    }
}

impl SemanticModel {
    pub(crate) fn array_type(&self, id: StructId) -> Option<(ArrayType, &ResolvedType)> {
        self.array
            .as_ref()?
            .classify(self.struct_origins.get(id.0)?)
    }

    /// 宣言と具体化した関数のどちらからでも、差し替える操作を引きます。
    fn array_operation(&self, id: FunctionId) -> Option<ArrayLeaf> {
        // 具体化は宣言と同じ名前の位置を持つので、位置で元の宣言へ対応づける。
        let name = self.signature_spans.get(id.0)?;
        let mut operations = self.array.as_ref()?.operations.iter();
        operations.find_map(|(operation, declaration)| match operation {
            Operation::Leaf(leaf) if self.signature_spans[declaration.0] == *name => Some(*leaf),
            _ => None,
        })
    }

    pub(super) fn creates_array_region(&self, id: FunctionId) -> bool {
        self.array_operation(id) == Some(ArrayLeaf::Fixed)
    }

    /// 具体化した関数が差し替える操作なら、その操作と要素型を返します。
    pub(crate) fn array_leaf(&self, id: FunctionId) -> Option<(ArrayLeaf, &ResolvedType)> {
        let leaf = self.array_operation(id)?;
        let signature = &self.signatures[id.0];
        let (_, element) = signature
            .params
            .iter()
            .map(|parameter| &parameter.ty)
            .chain([&signature.return_type])
            .find_map(|ty| match ty {
                ResolvedType::Struct(id) => self.array_type(*id),
                _ => None,
            })?;
        Some((leaf, element))
    }
}

impl ArrayBindings {
    fn classify<'a>(&self, origin: &'a ConcreteOrigin) -> Option<(ArrayType, &'a ResolvedType)> {
        let kind = if origin.declaration == self.source {
            ArrayType::Source
        } else if origin.declaration == self.array {
            ArrayType::Array
        } else {
            return None;
        };
        Some((kind, origin.arguments.first()?))
    }

    pub(super) fn creates_fixed(&self, id: FunctionId) -> bool {
        self.operations
            .contains(&(Operation::Leaf(ArrayLeaf::Fixed), id))
    }

    /// 宣言上のフィールドは要素の大きさを持つので、生成する表現が必ず占めるバイト数を別に決めます。
    pub(super) fn size_lower_bound(kind: ArrayType) -> u64 {
        match kind {
            ArrayType::Source => 1,
            // 長さと容量に8バイトずつ、ポインター2つに最低1バイトずつ。
            ArrayType::Array => 18,
        }
    }

    pub(super) fn resolve(
        program: &Program,
        globals: &ResolvedGlobals,
        module: ModuleId,
    ) -> Option<Self> {
        let import = |name| Import::resolve(&program.imports, module, name);
        let hosted = globals.alloc.as_ref()?.has_heap();
        if import("alloc") != globals.source_types.bundled_alloc {
            return None;
        }
        let mut bindings = Self {
            module,
            std: import("std")?,
            source: resolve_type(program, module, "Source")?,
            array: resolve_type(program, module, "Array")?,
            operations: Vec::with_capacity(OPERATIONS.len()),
        };
        for (operation, name, public) in OPERATIONS {
            let declared = |f: &crate::ast::FunctionDef| {
                f.module == module && f.owner == FunctionOwner::TopLevel && f.name.value == name
            };
            if operation == Operation::Leaf(ArrayLeaf::Heap) && !hosted {
                continue;
            }
            let (index, function) = unique(
                program
                    .functions
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| declared(f)),
            )?;
            let id = FunctionId(index);
            if function.public.is_some() != public
                || function.export.is_some()
                || function.callback.is_some()
                || !globals.function_names.iter().any(|(_, known)| *known == id)
                || !requires_only_copy(function, globals)
                || !bindings.declares(operation, id, globals)
            {
                return None;
            }
            bindings.operations.push((operation, id));
        }
        Some(bindings)
    }

    fn declares(&self, operation: Operation, id: FunctionId, globals: &ResolvedGlobals) -> bool {
        // 具体化の作業表では汎用宣言の署名が Unknown になる。具体化した署名は `valid_instance` で照合する。
        if globals.source_types.concrete_check {
            return true;
        }
        let element = ResolvedType::OpaqueParameter {
            declaration: id,
            index: 0,
        };
        let expected = self.signature(operation, &element, globals);
        expected.is_some() && expected.as_ref() == globals.signatures.get(id.0)
    }

    fn signature(
        &self,
        operation: Operation,
        element: &ResolvedType,
        globals: &ResolvedGlobals,
    ) -> Option<FunctionSignature> {
        use ParameterPassing::{Reference, Value};
        use ReferenceAccess::{Mutable, Shared};
        let source = || globals.array_struct(self.source, element);
        let array = || globals.array_struct(self.array, element);
        let size = primitive_type("i64")?;
        let unit = ResolvedType::Unit;
        let result = |ok| {
            let error = globals.alloc.as_ref()?.error;
            let result = io::result_of(globals, self.std, ok, error)?;
            Some(ResolvedType::Enum(result))
        };
        let (params, return_type) = match operation {
            Operation::Leaf(ArrayLeaf::Fixed) => (vec![(size, Value)], source()?),
            Operation::Leaf(ArrayLeaf::Heap) => (Vec::new(), source()?),
            Operation::Leaf(ArrayLeaf::Finish) => (vec![(source()?, Value)], unit),
            Operation::Leaf(ArrayLeaf::Create) => (
                vec![(source()?, Reference(Mutable)), (size, Value)],
                result(array()?)?,
            ),
            Operation::Leaf(ArrayLeaf::Check) => (
                vec![
                    (source()?, Reference(Shared)),
                    (array()?, Reference(Shared)),
                    (size, Value),
                ],
                unit,
            ),
            Operation::Leaf(ArrayLeaf::Resize) => (
                vec![(array()?, Reference(Mutable)), (size, Value)],
                ResolvedType::Bool,
            ),
            Operation::Leaf(ArrayLeaf::Append) => (
                vec![(array()?, Reference(Mutable)), (element.clone(), Value)],
                unit,
            ),
            Operation::Leaf(ArrayLeaf::Truncate) => {
                (vec![(array()?, Reference(Mutable)), (size, Value)], unit)
            }
            Operation::Leaf(ArrayLeaf::Free) => (
                vec![(source()?, Reference(Mutable)), (array()?, Value)],
                unit,
            ),
            Operation::Reserve | Operation::Push => {
                let last = match operation {
                    Operation::Push => element.clone(),
                    _ => size,
                };
                (
                    vec![
                        (source()?, Reference(Mutable)),
                        (array()?, Reference(Mutable)),
                        (last, Value),
                    ],
                    result(unit)?,
                )
            }
            Operation::Pop => {
                let arguments = std::slice::from_ref(element);
                let origins = globals.enum_origins.iter().enumerate();
                let option = origins
                    .filter(|(_, origin)| origin.arguments == arguments)
                    .map(|(index, _)| ResolvedType::Enum(EnumId(index)))
                    .find(|ty| {
                        globals
                            .standard_enum(ty, self.std)
                            .is_some_and(|(_, name, _)| name == "Option")
                    })?;
                (vec![(array()?, Reference(Mutable))], option)
            }
            Operation::Clear => (vec![(array()?, Reference(Mutable))], unit),
        };
        Some(FunctionSignature {
            params: params
                .into_iter()
                .map(|(ty, passing)| ParameterType { ty, passing })
                .collect(),
            return_type,
        })
    }

    pub(super) fn valid_instance(
        &self,
        key: &InstanceKey,
        signature: &FunctionSignature,
        globals: &ResolvedGlobals,
    ) -> bool {
        let mut operations = self.operations.iter();
        let Some(&(operation, _)) = operations.find(|(_, id)| *id == key.declaration) else {
            return true;
        };
        // 要素型そのものの誤りは別に診断済みで、宣言の食い違いではない。
        let poisoned = signature.return_type.contains_unknown()
            || signature.params.iter().any(|p| p.ty.contains_unknown());
        let [element] = key.arguments.as_slice() else {
            return false;
        };
        poisoned || self.signature(operation, element, globals).as_ref() == Some(signature)
    }
}

fn resolve_type(program: &Program, module: ModuleId, name: &str) -> Option<NamedTypeDeclId> {
    let (index, definition) = unique(
        program
            .structs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.module == module && s.name.value == name),
    )?;
    let ([parameter], [field]) = (
        definition.type_parameters.as_slice(),
        definition.fields.as_slice(),
    ) else {
        return None;
    };
    let holds_element = matches!(&field.field_type,
        TypeSyntax::Named { name, module: None, arguments, .. }
            if *name == parameter.value && arguments.is_empty());
    (definition.public.is_some()
        && definition.move_span.is_some()
        && definition.repr_c.is_none()
        && field.name.value == "element"
        && holds_element)
        .then_some(NamedTypeDeclId::Struct(index))
}

fn requires_only_copy(function: &crate::ast::FunctionDef, globals: &ResolvedGlobals) -> bool {
    let ([_], [bounds]) = (
        function.type_parameters.as_slice(),
        function.bounds.as_slice(),
    ) else {
        return false;
    };
    matches!(bounds.as_slice(), [bound]
        if globals.unshadowed_builtin_bound(function.module, bound) == Some(BuiltinBound::Copy))
}

#[cfg(test)]
mod tests;
