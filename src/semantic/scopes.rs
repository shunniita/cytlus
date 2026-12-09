//! 関数本体を走査するあいだの束縛表です。
//!
//! 名前の登録・解決・可視性と、束縛ごとの初期化状態・由来を持ちます。本体走査と型付けの
//! 両方が引くので、どちらにも属さないモジュールに置いています。

use std::collections::HashSet;

use super::{is_reserved_overflow_name, report_duplicate, validate_declaration_name};
use crate::ast::{Identifier, Mutability};
use crate::creserved::{NamePosition, classify_rejected};
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::types::{ReferenceAccess, ResolvedType};

/// 束縛が今どの段にあるかです。
///
/// `Initializing` は初期値を解析している最中で、参照されたら初期化前使用になります。
/// `Invalid` は宣言そのものを診断済みで、参照しても派生診断を出しません。
#[derive(Debug, Clone, PartialEq)]
enum BindingState {
    Initializing,
    Initialized(ResolvedType),
    Invalid,
}

/// 束縛の状態の種別です。型を伴わないので、借用を持ち越さずに分岐できます。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BindingKind {
    Initializing,
    Initialized,
    Invalid,
}

/// スコープ内の束縛を指します。宣言してから初期化を終えるまでの間に使います。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BindingId {
    scope: usize,
    index: usize,
}

/// 束縛の由来です。代入検査がrootの由来から更新可否と診断の文言を決めます。
///
/// 仮引数も可変性を持つのは、`mut`付き仮引数を未対応として拒否したあと、その変数への代入に
/// 仮引数更新の診断を重ねないためです。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BindingOrigin {
    Local(Mutability),
    Parameter(Mutability),
    ReferenceParameter(ReferenceAccess),
}

impl BindingOrigin {
    pub(super) fn mutability(self) -> Mutability {
        match self {
            BindingOrigin::Local(mutability) | BindingOrigin::Parameter(mutability) => mutability,
            BindingOrigin::ReferenceParameter(ReferenceAccess::Shared) => Mutability::Immutable,
            BindingOrigin::ReferenceParameter(ReferenceAccess::Mutable) => Mutability::Mutable,
        }
    }

    fn make_mutable(&mut self) {
        match self {
            BindingOrigin::ReferenceParameter(access) => *access = ReferenceAccess::Mutable,
            BindingOrigin::Local(mutability) | BindingOrigin::Parameter(mutability) => {
                *mutability = Mutability::Mutable
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Binding {
    name: String,
    declaration: Span,
    state: BindingState,
    /// `resolve`はこのfieldを見ない。可変性は名前解決や型に影響しないため。
    origin: BindingOrigin,
}

/// 関数本体を走査するあいだの束縛表です。
///
/// 束縛は宣言を走査した時点でスコープへ入ります。そのため宣言より前の参照は、その束縛を
/// まだ見ません。参照位置と宣言位置を比べる仕組みを別に足さなくても、位置による解決規則が
/// 走査順から自然に出ます。
///
/// 仮引数と関数直下のブロックは同一スコープです。関数へ入るときに1回だけスコープを開き、
/// 関数直下のブロックでは開きません。内側のブロックだけが新しいスコープを開きます。
#[derive(Debug, Default, Clone)]
pub(super) struct ScopeStack {
    scopes: Vec<Vec<Binding>>,
    capture_boundary: Option<usize>,
    pub(super) captures: Vec<CapturedRoot>,
}

#[derive(Debug, Clone)]
pub(super) struct CapturedRoot {
    pub name: String,
    pub declaration: Span,
    pub origin: BindingOrigin,
    pub ty: Option<ResolvedType>,
    pub uses: Vec<Span>,
}

impl ScopeStack {
    pub(super) fn for_literal(&self) -> Self {
        Self {
            scopes: self.scopes.clone(),
            capture_boundary: Some(self.scopes.len()),
            captures: Vec::new(),
        }
    }

    pub(super) fn capture(&mut self, declaration: Span, usage: Span) {
        let Some(boundary) = self.capture_boundary else {
            return;
        };
        let Some(binding) = self.scopes[..boundary]
            .iter()
            .flatten()
            .find(|b| b.declaration == declaration)
        else {
            return;
        };
        if let Some(capture) = self
            .captures
            .iter_mut()
            .find(|c| c.declaration == declaration)
        {
            if !capture.uses.contains(&usage) {
                capture.uses.push(usage);
            }
        } else {
            self.captures.push(CapturedRoot {
                name: binding.name.clone(),
                declaration,
                origin: binding.origin,
                ty: match &binding.state {
                    BindingState::Initialized(ty) => Some(ty.clone()),
                    _ => None,
                },
                uses: vec![usage],
            });
        }
    }
    pub(super) fn set_reference_parameter(&mut self, name: &Identifier, access: ReferenceAccess) {
        let binding = self
            .scopes
            .last_mut()
            .unwrap()
            .iter_mut()
            .find(|b| b.declaration == name.token.span);
        if let Some(binding) = binding {
            binding.origin = BindingOrigin::ReferenceParameter(access);
        }
    }

    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn enter_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    pub(super) fn leave_scope(&mut self) {
        self.scopes
            .pop()
            .expect("leave_scope requires a matching enter_scope");
    }

    /// 束縛を、初期値を解析する前に現在のスコープへ登録します。
    ///
    /// 登録を初期値より先に行うのは、初期値がその名前を参照した場合に外側へ解決させない
    /// ためです。外側へ解決するとCytlusは外側の値を意味しますが、生成Cは宣言子の時点で
    /// 内側のスコープが始まるので自分自身の未初期化値を読み、両者が食い違います。
    ///
    /// 同一スコープに同名があれば再宣言として診断し、登録しません。外側スコープの同名は
    /// shadowing として許します。予約名と構造体名との衝突はここで診断し、束縛は `Invalid`
    /// として登録します。捨てずに残すのは、以降の参照が未定義として二重に診断されるのを
    /// 防ぐためです。
    pub(super) fn declare_binding(
        &mut self,
        name: &Identifier,
        mutability: Mutability,
        struct_names: &HashSet<&str>,
        import_names: &HashSet<&str>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<BindingId> {
        let is_allowed = {
            let scope = self
                .scopes
                .last()
                .expect("declare_binding requires an open scope");
            if scope.iter().any(|binding| binding.name == name.value) {
                report_duplicate(diagnostics, "variable", &name.value, name.token.span);
                self.merge_redeclared_mutability(&name.value, mutability);
                return None;
            }
            if import_names.contains(name.value.as_str()) {
                diagnostics.push(Diagnostic::new(
                    format!(
                        "variable name `{}` conflicts with imported module `{}`",
                        name.value, name.value
                    ),
                    name.token.span,
                ));
                false
            } else {
                // 同一スコープの重複は上で早期 return するので、ここへ来た名前は一意である。
                validate_declaration_name(name, "variable", struct_names, true, diagnostics)
            }
        };

        let scope_index = self.scopes.len() - 1;
        let scope = &mut self.scopes[scope_index];
        let index = scope.len();
        scope.push(Binding {
            name: name.value.clone(),
            declaration: name.token.span,
            state: if is_allowed {
                BindingState::Initializing
            } else {
                BindingState::Invalid
            },
            origin: BindingOrigin::Local(mutability),
        });

        Some(BindingId {
            scope: scope_index,
            index,
        })
    }

    /// 初期値の解析が終わった束縛へ、解決済みの型を与えます。
    ///
    /// 宣言時に既に診断済みの束縛は `Invalid` のまま据え置きます。型を与えてしまうと、
    /// 以降の参照が診断済みの宣言を有効なものとして扱ってしまいます。
    pub(super) fn complete_binding(&mut self, id: BindingId, ty: ResolvedType) {
        let binding = &mut self.scopes[id.scope][id.index];
        if binding.state != BindingState::Invalid {
            binding.state = BindingState::Initialized(ty);
        }
    }

    /// 初期値の解析が失敗した束縛を無効にします。
    pub(super) fn invalidate_binding(&mut self, id: BindingId) {
        self.scopes[id.scope][id.index].state = BindingState::Invalid;
    }

    /// 参照を、その時点で見えている最も内側の束縛へ解決します。
    ///
    /// 解決できたときだけ型を返します。`None` は「引き当てられなかった」ことを表し、
    /// 型が未確定であることとは区別します。束縛が持つ型が `Unknown` でも引き当て自体は
    /// 成功しているので、`Some(Unknown)` になります。両者を混ぜると、型がまだ決まらない
    /// 束縛を参照しただけで失敗として伝播してしまいます。
    ///
    /// どのスコープにも無ければ未定義として診断します。まだ走査していない後続の宣言は
    /// スコープに入っていないので、ここから見えることはありません。
    ///
    /// 見つかった束縛が初期化中または無効なときは、外側の同名へは落としません。名前は
    /// 既にその束縛へ解決されており、外側へ落とすと解決先が位置によって変わってしまいます。
    pub(super) fn resolve(
        &mut self,
        name: &Identifier,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<ResolvedType> {
        if let Some(declaration) = self.binding_declaration(&name.value) {
            self.capture(declaration, name.token.span);
        }
        if let Some(binding) = self.lookup(&name.value) {
            return match &binding.state {
                BindingState::Initialized(ty) => Some(ty.clone()),
                // 初期化中の束縛はここで止める。外側の同名へ落とすと生成Cと意味がずれる。
                BindingState::Initializing => {
                    diagnostics.push(Diagnostic::new(
                        format!("`{}` is used before it is initialized", name.value),
                        name.token.span,
                    ));
                    None
                }
                // 宣言時に診断済みなので、参照では重ねない
                BindingState::Invalid => None,
            };
        }

        diagnostics.push(Diagnostic::new(
            format!("undefined variable `{}`", name.value),
            name.token.span,
        ));
        None
    }

    /// 束縛が今どの段にあるかだけを返します。
    ///
    /// 借用を持ち越さずに分岐したい呼び出し側のために、状態の種別だけを写して返します。
    pub(super) fn binding_kind(&self, name: &str) -> Option<BindingKind> {
        self.lookup(name).map(|binding| match binding.state {
            BindingState::Initializing => BindingKind::Initializing,
            BindingState::Initialized(_) => BindingKind::Initialized,
            BindingState::Invalid => BindingKind::Invalid,
        })
    }

    /// 名前から、解決先自身の由来を返します。
    ///
    /// `resolve`と同じ探索なので、shadowingで解決される束縛と可変性を引く束縛は常に一致します。
    pub(super) fn binding_origin(&self, name: &str) -> Option<BindingOrigin> {
        let binding = self.lookup(name)?;
        if self.capture_boundary.is_some_and(|boundary| {
            self.scopes[..boundary]
                .iter()
                .flatten()
                .any(|outer| outer.declaration == binding.declaration)
        }) {
            Some(BindingOrigin::Local(Mutability::Immutable))
        } else {
            Some(binding.origin)
        }
    }

    /// 現在見えている束縛の解決済み型を、診断を追加せずに返します。
    ///
    /// 代入先の型付けが成功した後、その同じrootからfield・添字の型を投影するための
    /// 読み取り専用経路です。初期化中・無効な束縛は型を持たないものとして扱います。
    pub(super) fn resolved_binding_type(&self, name: &str) -> Option<&ResolvedType> {
        self.lookup(name).and_then(|binding| match &binding.state {
            BindingState::Initialized(ty) => Some(ty),
            BindingState::Initializing | BindingState::Invalid => None,
        })
    }

    fn lookup(&self, name: &str) -> Option<&Binding> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.iter().find(|binding| binding.name == name))
    }

    pub(super) fn binding_declaration(&self, name: &str) -> Option<Span> {
        self.lookup(name).map(|binding| binding.declaration)
    }

    /// 同一スコープの再宣言が拒否されたとき、残る先の束縛へ再宣言側の`mut`を引き継ぎます。
    ///
    /// どちらかに`mut`があれば利用者は可変を意図しています。先の束縛の可変性のまま代入を
    /// 咎めると、再宣言の診断から派生した2件目の診断になります。
    fn merge_redeclared_mutability(&mut self, name: &str, mutability: Mutability) {
        if mutability == Mutability::Immutable {
            return;
        }
        let scope = self
            .scopes
            .last_mut()
            .expect("a redeclaration requires an open scope");
        if let Some(binding) = scope.iter_mut().find(|binding| binding.name == name) {
            binding.origin.make_mutable();
        }
    }

    /// 診断済みの仮引数をスコープへ登録します。
    ///
    /// 仮引数名の予約名・構造体名衝突・重複は global 収集が既に診断しています。ここで
    /// `declare_binding` を通すと同じ誤りに2件目の診断が付くので、判定だけを黙って
    /// やり直し、無効な束縛は無効のまま登録します。捨てないのは、以降の参照が未定義として
    /// さらに診断されるのを防ぐためです。
    ///
    /// `mut`付きの仮引数は可変として登録します。`mut`はglobal収集が既に診断しているので、
    /// その変数への代入に仮引数更新の診断を重ねません。
    pub(super) fn declare_parameter(
        &mut self,
        name: &Identifier,
        mutability: Mutability,
        struct_names: &HashSet<&str>,
        import_names: &HashSet<&str>,
        ty: ResolvedType,
    ) {
        let scope = self
            .scopes
            .last_mut()
            .expect("declare_parameter requires an open scope");
        if scope.iter().any(|binding| binding.name == name.value) {
            self.merge_redeclared_mutability(&name.value, mutability);
            return;
        }

        let is_allowed = !super::is_reserved_type_name(&name.value)
            && !struct_names.contains(name.value.as_str())
            && !import_names.contains(name.value.as_str())
            && !is_reserved_overflow_name(&name.value)
            && classify_rejected(&name.value, NamePosition::BlockScope).is_none();
        scope.push(Binding {
            name: name.value.clone(),
            declaration: name.token.span,
            state: if is_allowed {
                BindingState::Initialized(ty)
            } else {
                BindingState::Invalid
            },
            origin: BindingOrigin::Parameter(mutability),
        });
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::diagnostic::Span;
    use crate::token::{Token, TokenType};
    use crate::types::IntWidth;

    // --- 4.4 スコープの出入り・再宣言・可視性 ---
    //
    // スコープ表を直接駆動する。

    pub(in crate::semantic) fn ident(name: &str, start: usize) -> Identifier {
        Identifier {
            token: Token {
                token_type: TokenType::Ident(name.to_string()),
                literal: name.to_string(),
                span: Span::new(start, start + name.len()),
            },
            value: name.to_string(),
        }
    }

    pub(in crate::semantic) fn i32_ty() -> ResolvedType {
        ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        }
    }

    /// 宣言してすぐ初期化済みにする、4.4 の可視性テスト向けのヘルパです。
    ///
    /// 初期値の解析中に相当する `Initializing` 状態は 4.5 のテストが直接扱います。
    pub(in crate::semantic) fn declare_ready(
        scopes: &mut ScopeStack,
        name: &Identifier,
        ty: ResolvedType,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        declare_ready_with(scopes, name, Mutability::Immutable, ty, diagnostics)
    }

    /// `declare_ready`の可変版です。由来の照会を確かめるテストが使います。
    fn declare_ready_with(
        scopes: &mut ScopeStack,
        name: &Identifier,
        mutability: Mutability,
        ty: ResolvedType,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        match scopes.declare_binding(
            name,
            mutability,
            &HashSet::new(),
            &HashSet::new(),
            diagnostics,
        ) {
            Some(id) => {
                scopes.complete_binding(id, ty);
                true
            }
            None => false,
        }
    }

    #[test]
    fn a_parameter_and_a_function_level_local_share_one_scope() {
        // 仮引数と関数直下のブロックは同一スコープなので、同名は再宣言になる
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("value", 0), i32_ty(), &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        declare_ready(&mut scopes, &ident("value", 20), i32_ty(), &mut diagnostics);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(20, 25));
    }

    #[test]
    fn redeclaring_in_the_same_inner_scope_is_reported_at_the_second_declaration() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("x", 5), i32_ty(), &mut diagnostics);
        declare_ready(&mut scopes, &ident("x", 30), i32_ty(), &mut diagnostics);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(30, 31));
    }

    #[test]
    fn a_reference_before_any_declaration_of_that_name_is_undefined() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        let resolved = scopes.resolve(&ident("later", 3), &mut diagnostics);
        declare_ready(&mut scopes, &ident("later", 40), i32_ty(), &mut diagnostics);

        assert_eq!(resolved, None);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(3, 8));
    }

    #[test]
    fn a_binding_stops_resolving_once_its_scope_is_left() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("inner", 10), i32_ty(), &mut diagnostics);
        let inside = scopes.resolve(&ident("inner", 20), &mut diagnostics);
        scopes.leave_scope();
        let outside = scopes.resolve(&ident("inner", 40), &mut diagnostics);

        assert_eq!(inside, Some(i32_ty()));
        assert_eq!(outside, None);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(40, 45));
    }

    #[test]
    fn an_inner_declaration_shadows_an_outer_one_from_its_declaration_onward() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("x", 0), i32_ty(), &mut diagnostics);

        scopes.enter_scope();
        // 内側の宣言より前なので外側へ解決する。この形は現在コンパイルでき、
        // 生成Cも妥当なため、拒否へ変えると既存の受理範囲を狭める。
        let before_inner = scopes.resolve(&ident("x", 20), &mut diagnostics);
        declare_ready(
            &mut scopes,
            &ident("x", 30),
            ResolvedType::Bool,
            &mut diagnostics,
        );
        let after_inner = scopes.resolve(&ident("x", 40), &mut diagnostics);
        scopes.leave_scope();

        let after_leaving = scopes.resolve(&ident("x", 60), &mut diagnostics);

        assert_eq!(
            before_inner,
            Some(i32_ty()),
            "outer binding before the inner one"
        );
        assert_eq!(
            after_inner,
            Some(ResolvedType::Bool),
            "innermost binding wins"
        );
        assert_eq!(after_leaving, Some(i32_ty()), "outer binding again");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn shadowing_an_outer_name_is_not_a_redeclaration() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("x", 0), i32_ty(), &mut diagnostics);
        scopes.enter_scope();
        declare_ready(
            &mut scopes,
            &ident("x", 30),
            ResolvedType::Bool,
            &mut diagnostics,
        );

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn a_parameter_resolves_inside_the_function_scope() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("value", 0), i32_ty(), &mut diagnostics);
        scopes.enter_scope();
        let resolved = scopes.resolve(&ident("value", 50), &mut diagnostics);

        assert_eq!(resolved, Some(i32_ty()));
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    // --- 束縛の由来 ---

    #[test]
    fn a_plain_let_binding_has_local_immutable_origin() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("x", 0), i32_ty(), &mut diagnostics);

        assert_eq!(
            scopes.binding_origin("x"),
            Some(BindingOrigin::Local(Mutability::Immutable))
        );
    }

    #[test]
    fn a_let_mut_binding_has_local_mutable_origin() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        declare_ready_with(
            &mut scopes,
            &ident("x", 0),
            Mutability::Mutable,
            i32_ty(),
            &mut diagnostics,
        );

        assert_eq!(
            scopes.binding_origin("x"),
            Some(BindingOrigin::Local(Mutability::Mutable))
        );
    }

    #[test]
    fn a_plain_parameter_has_parameter_origin() {
        let mut scopes = ScopeStack::new();

        scopes.enter_scope();
        scopes.declare_parameter(
            &ident("value", 0),
            Mutability::Immutable,
            &HashSet::new(),
            &HashSet::new(),
            i32_ty(),
        );

        assert_eq!(
            scopes.binding_origin("value"),
            Some(BindingOrigin::Parameter(Mutability::Immutable))
        );
    }

    #[test]
    fn a_mut_parameter_has_a_mutable_parameter_origin() {
        // `mut` 付きparameterは診断で拒否済みなので、可変として登録して
        // 仮引数への代入の診断を重ねない。
        let mut scopes = ScopeStack::new();

        scopes.enter_scope();
        scopes.declare_parameter(
            &ident("value", 0),
            Mutability::Mutable,
            &HashSet::new(),
            &HashSet::new(),
            i32_ty(),
        );

        assert_eq!(
            scopes.binding_origin("value"),
            Some(BindingOrigin::Parameter(Mutability::Mutable))
        );
    }

    #[test]
    fn shadowing_an_outer_immutable_with_an_inner_mutable_binding_resolves_to_the_inner_origin() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("x", 0), i32_ty(), &mut diagnostics);

        scopes.enter_scope();
        declare_ready_with(
            &mut scopes,
            &ident("x", 30),
            Mutability::Mutable,
            i32_ty(),
            &mut diagnostics,
        );
        let inside = scopes.binding_origin("x");
        scopes.leave_scope();
        let outside = scopes.binding_origin("x");

        assert_eq!(inside, Some(BindingOrigin::Local(Mutability::Mutable)));
        assert_eq!(outside, Some(BindingOrigin::Local(Mutability::Immutable)));
    }

    #[test]
    fn shadowing_an_outer_mutable_with_an_inner_immutable_binding_resolves_to_the_inner_origin() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        declare_ready_with(
            &mut scopes,
            &ident("x", 0),
            Mutability::Mutable,
            i32_ty(),
            &mut diagnostics,
        );

        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("x", 30), i32_ty(), &mut diagnostics);
        let inside = scopes.binding_origin("x");
        scopes.leave_scope();
        let outside = scopes.binding_origin("x");

        assert_eq!(inside, Some(BindingOrigin::Local(Mutability::Immutable)));
        assert_eq!(outside, Some(BindingOrigin::Local(Mutability::Mutable)));
    }

    // --- 4.5 初期化中の束縛とローカル宣言名 ---

    #[test]
    fn a_name_referenced_inside_its_own_initializer_is_used_before_initialization() {
        // 外側に同名があっても外へは解決しない。外へ解決するとCytlusは外側の値を意味する一方、
        // 生成Cは宣言子の時点で内側のスコープが始まるため自分自身の未初期化値を読む。
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();
        let no_structs = HashSet::new();

        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("x", 0), i32_ty(), &mut diagnostics);

        scopes.enter_scope();
        let id = scopes
            .declare_binding(
                &ident("x", 20),
                Mutability::Immutable,
                &no_structs,
                &HashSet::new(),
                &mut diagnostics,
            )
            .expect("shadowing an outer name is not a redeclaration");
        let inside_initializer = scopes.resolve(&ident("x", 30), &mut diagnostics);
        scopes.complete_binding(id, ResolvedType::Bool);

        assert_eq!(inside_initializer, None);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(30, 31));
    }

    #[test]
    fn an_initializer_that_does_not_name_the_binding_leaves_it_undiagnosed() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();
        let no_structs = HashSet::new();

        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("x", 0), i32_ty(), &mut diagnostics);

        scopes.enter_scope();
        let id = scopes
            .declare_binding(
                &ident("x", 20),
                Mutability::Immutable,
                &no_structs,
                &HashSet::new(),
                &mut diagnostics,
            )
            .expect("shadowing an outer name is not a redeclaration");
        scopes.complete_binding(id, ResolvedType::Bool);
        let after = scopes.resolve(&ident("x", 40), &mut diagnostics);

        assert_eq!(after, Some(ResolvedType::Bool));
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn a_local_named_unit_is_rejected_at_its_declaration() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        scopes.declare_binding(
            &ident("Unit", 12),
            Mutability::Immutable,
            &HashSet::new(),
            &HashSet::new(),
            &mut diagnostics,
        );

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(12, 16));
        assert!(diagnostics[0].message.contains("Unit"));
    }

    #[test]
    fn a_local_colliding_with_a_struct_name_is_rejected_at_its_declaration() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();
        let structs: HashSet<&str> = ["Point"].into_iter().collect();

        scopes.enter_scope();
        scopes.declare_binding(
            &ident("Point", 7),
            Mutability::Immutable,
            &structs,
            &HashSet::new(),
            &mut diagnostics,
        );

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(7, 12));
        assert!(diagnostics[0].message.contains("struct"));
    }

    #[test]
    fn a_binding_rejected_at_its_declaration_adds_no_diagnostic_when_referenced() {
        // 宣言で既に1件出しているので、参照のたびに未定義を重ねない
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        scopes.declare_binding(
            &ident("Unit", 12),
            Mutability::Immutable,
            &HashSet::new(),
            &HashSet::new(),
            &mut diagnostics,
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");

        let referenced = scopes.resolve(&ident("Unit", 40), &mut diagnostics);

        assert_eq!(referenced, None);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    }

    #[test]
    fn a_binding_whose_initializer_failed_suppresses_derived_diagnostics() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        let id = scopes
            .declare_binding(
                &ident("broken", 0),
                Mutability::Immutable,
                &HashSet::new(),
                &HashSet::new(),
                &mut diagnostics,
            )
            .expect("a fresh name declares cleanly");
        scopes.invalidate_binding(id);

        let referenced = scopes.resolve(&ident("broken", 40), &mut diagnostics);

        assert_eq!(referenced, None);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn completing_a_binding_that_failed_during_initialization_does_not_validate_it() {
        let mut scopes = ScopeStack::new();
        let mut diagnostics = Vec::new();

        scopes.enter_scope();
        let id = scopes
            .declare_binding(
                &ident("x", 0),
                Mutability::Immutable,
                &HashSet::new(),
                &HashSet::new(),
                &mut diagnostics,
            )
            .expect("a fresh name declares cleanly");
        // 初期値の中で自分自身を参照した
        let inside = scopes.resolve(&ident("x", 10), &mut diagnostics);
        scopes.invalidate_binding(id);
        scopes.complete_binding(id, i32_ty());

        let after = scopes.resolve(&ident("x", 30), &mut diagnostics);

        assert_eq!(inside, None);
        assert_eq!(
            after, None,
            "an invalidated binding must not be validated by a later completion"
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    }
}
