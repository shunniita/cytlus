//! 要素型が `Copy` を満たすかを調べ、違反を書いた位置を決めます。
use super::*;
use generic_types::{GenericCall, TypeError};

/// 具体化した同梱の型のうち、要素型が `Copy` を満たさないものを記録します。
///
/// 型仮引数を含む複合型は、具体化した後の型で調べます。
pub(in crate::semantic) fn violations(
    globals: &ResolvedGlobals,
    moves: &moves::MoveKinds,
) -> Vec<(StructId, TypeError)> {
    (0..globals.struct_origins.len())
        .map(StructId)
        .filter_map(|id| {
            let (_, element) = globals.array_type(id)?;
            let satisfied = match element {
                ResolvedType::OpaqueParameter { .. } => {
                    globals.has_builtin_bound(element, BuiltinBound::Copy)
                }
                _ if element.contains_unknown() || !moves.type_is_valid(element) => true,
                _ if globals.depends_on_type_parameter(element) => true,
                _ => BuiltinBound::Copy.accepts_concrete(element, moves),
            };
            (!satisfied).then(|| (id, TypeError::Element(element.clone())))
        })
        .collect()
}

/// 要素型の違反を、それを書いた位置の診断にします。
#[derive(Clone, Copy)]
pub(in crate::semantic) struct Locator<'a> {
    pub(in crate::semantic) program: &'a Program,
    pub(in crate::semantic) globals: &'a ResolvedGlobals,
}

impl Locator<'_> {
    fn message(self, element: &ResolvedType) -> String {
        let shown = typing::display_type_in(element, self.globals, false);
        match element {
            ResolvedType::OpaqueParameter { .. } => {
                format!("type parameter `{shown}` is missing built-in bound `Copy`")
            }
            _ => self
                .globals
                .concrete_bound_failure(&shown, traits::Bound::Builtin(BuiltinBound::Copy)),
        }
    }

    /// `ty` をたどると、`element` を要素に持つ同梱の型に至るかを返します。
    ///
    /// 型引数のない型の内側はたどりません。原因はその宣言のフィールドに書かれています。
    fn leads_to(
        self,
        ty: &ResolvedType,
        element: &ResolvedType,
        seen: &mut Vec<NamedTypeId>,
    ) -> bool {
        let id = match ty {
            ResolvedType::Struct(id) => NamedTypeId::Struct(*id),
            ResolvedType::Enum(id) => NamedTypeId::Enum(*id),
            ResolvedType::Array { element: inner, .. }
            | ResolvedType::Slice { element: inner, .. } => {
                return self.leads_to(inner, element, seen);
            }
            ResolvedType::Tuple(types) => {
                return types.iter().any(|ty| self.leads_to(ty, element, seen));
            }
            _ => return false,
        };
        if seen.contains(&id) {
            return false;
        }
        seen.push(id);
        let globals = self.globals;
        let (origin, contained): (_, Vec<&ResolvedType>) = match id {
            NamedTypeId::Struct(id) => {
                if globals.array_type(id).is_some_and(|(_, e)| e == element) {
                    return true;
                }
                let fields = &globals.structs[id.0].fields;
                (
                    &globals.struct_origins[id.0],
                    fields.iter().map(|f| &f.ty).collect(),
                )
            }
            NamedTypeId::Enum(id) => {
                let variants = &globals.enums[id.0].variants;
                (
                    &globals.enum_origins[id.0],
                    variants
                        .iter()
                        .flat_map(|v| &v.payload)
                        .map(|p| &p.ty)
                        .collect(),
                )
            }
        };
        !origin.arguments.is_empty()
            && origin
                .arguments
                .iter()
                .chain(contained)
                .any(|ty| self.leads_to(ty, element, seen))
    }

    fn reaches(self, ty: &ResolvedType, element: &ResolvedType) -> bool {
        self.leads_to(ty, element, &mut Vec::new())
    }

    fn first_use<'t>(
        self,
        uses: impl IntoIterator<Item = &'t (Span, ResolvedType)>,
        element: &ResolvedType,
    ) -> Option<Span> {
        uses.into_iter()
            .filter(|(_, ty)| self.reaches(ty, element))
            .map(|(span, _)| *span)
            .min_by_key(|span| (span.start, span.end))
    }

    /// 型宣言のうち、原因の型を書いたフィールドかペイロードの位置です。
    fn definition(self, element: &ResolvedType) -> Option<Span> {
        self.first_use(&self.globals.source_types.declared, element)
    }

    /// 宣言の検査で見つけた違反です。
    pub(in crate::semantic) fn in_declarations(
        self,
        element: &ResolvedType,
        call: Option<Span>,
    ) -> Diagnostic {
        let span = self
            .first_use(&self.globals.source_types.entries, element)
            .or_else(|| self.definition(element))
            .or(call)
            .unwrap_or_else(|| {
                let bindings = self.globals.array.as_ref().expect("a bundled element type");
                import_span(self.program, bindings.module)
            });
        Diagnostic::new(self.message(element), span)
    }

    /// 汎用関数の宣言の中の呼び出しで見つけた、具体的な要素型の違反です。
    ///
    /// 呼び出しの境界検査が同じ違反を報告するなら `None` を返します。
    pub(in crate::semantic) fn in_call(
        self,
        call: &GenericCall,
        element: &ResolvedType,
    ) -> Option<Diagnostic> {
        let copy = traits::Bound::Builtin(BuiltinBound::Copy);
        let mut arguments = call.type_arguments.iter().enumerate();
        if arguments.any(|(index, ty)| {
            let bounds = self.globals.bounds_of(call.target, index);
            ty == element && bounds.is_some_and(|bounds| bounds.contains(&copy))
        }) {
            return None;
        }
        let uses = |signature: &FunctionSignature| {
            let mut types = signature.params.iter().map(|parameter| &parameter.ty);
            types.any(|ty| self.reaches(ty, element))
                || self.reaches(&signature.return_type, element)
        };
        // 呼び出し先の宣言や型の定義に書かれた違反は、どの呼び出しのせいでもない。
        let caused = uses(&call.signature) && !uses(&self.globals.signatures[call.target.0]);
        Some(if caused {
            Diagnostic::new(self.message(element), call.explicit_span)
        } else {
            self.in_declarations(element, Some(call.explicit_span))
        })
    }

    /// 具体化した関数で見つけた違反です。引数、戻り値、本体の順に、書いた位置を探します。
    pub(in crate::semantic) fn in_function(
        self,
        declaration: FunctionId,
        signature: &FunctionSignature,
        body: &[(Span, ResolvedType)],
        element: &ResolvedType,
    ) -> Diagnostic {
        let function = &self.program.functions[declaration.0];
        let parameter = function
            .params
            .iter()
            .zip(&signature.params)
            .filter(|(_, ty)| self.reaches(&ty.ty, element))
            .find_map(|(syntax, _)| {
                parameter_type_syntax(&syntax.param_type, None, &mut Vec::new())
            })
            .map(|(syntax, ..)| syntax.span());
        let returned = function
            .return_type
            .as_ref()
            .filter(|_| self.reaches(&signature.return_type, element))
            .map(TypeSyntax::span);
        let span = parameter
            .or(returned)
            .or_else(|| self.first_use(body, element))
            .or_else(|| self.definition(element))
            .unwrap_or(function.name.token.span);
        Diagnostic::new(self.message(element), span)
    }
}
