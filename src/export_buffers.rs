//! 公開関数の長さの仮引数を、本体の変数に置き換えます。
//!
//! C からはポインターと長さを受け取り、Cytlus からはスライスだけを受け取る関数にするためです。

use crate::ast::{
    Expression, FunctionDef, Identifier, LengthOf, Mutability, Parameter, Program, Statement,
};
use crate::diagnostic::{Diagnostic, Span};
use crate::semantic::FunctionAbi;
use crate::semantic::extern_buffers::split_extern_parameters;

use crate::token::{Token, TokenType};
use crate::types::{ParameterPassing, ResolvedType};
use crate::validated::ValidatedProgram;

#[cfg(test)]
mod tests;

/// 対応に誤りがある関数は書き換えません。診断は署名の検査が出します。
pub(crate) fn bind_lengths(program: &mut Program) {
    for function in &mut program.functions {
        let has_length = function.params.iter().any(|p| p.length_of.is_some());
        if function.export.is_some() && function.type_parameters.is_empty() && has_length {
            bind_function(function);
        }
    }
}

/// C から受け取る入口をまだ出力できない、公開関数の仮引数です。
pub(crate) fn unsupported_parameters(validated: &ValidatedProgram<'_>) -> Vec<Diagnostic> {
    validated
        .defined_functions()
        .filter(|(_, function)| function.export.is_some())
        .flat_map(|(id, function)| {
            let signature = validated.function_signature(id);
            function.params.iter().zip(&signature.params)
        })
        .filter(|(_, parameter)| {
            parameter.passing != ParameterPassing::Value
                && !matches!(parameter.ty, ResolvedType::Slice { .. })
        })
        .map(|(parameter, _)| {
            Diagnostic::new(
                "`#[export]` functions cannot receive this parameter type yet",
                parameter.param_type.span(),
            )
        })
        .collect()
}

fn bind_function(function: &mut FunctionDef) {
    let abi = Some(FunctionAbi::Exported);
    if split_extern_parameters(&function.params, abi, &mut Vec::new())
        .layout
        .is_none()
    {
        return;
    }
    let declared = std::mem::take(&mut function.params);
    let lengths = declared
        .iter()
        .filter_map(|parameter| Some(binding(parameter, parameter.length_of.as_ref()?)));
    function.body.statements.splice(0..0, lengths);
    function.params = declared
        .iter()
        .filter(|parameter| parameter.length_of.is_none())
        .cloned()
        .collect();
    function.export_parameters = Some(declared);
}

/// `let n = samples.len as size_t;` を作ります。
///
/// 位置を鍵にした表で衝突しないように、`samples`、`samples.len`、変換、変換先は、どれも違う範囲にします。
/// 型注釈は、変換先と同じ型構文を2回登録することになるので付けません。
fn binding(parameter: &Parameter, attribute: &LengthOf) -> Statement {
    let name = parameter
        .binding_name()
        .expect("exported parameters have names");
    let end = attribute.span.end;
    let token = |token_type, literal: &str, span| Token {
        token_type,
        literal: literal.to_owned(),
        span,
    };
    let bracket = Span::new(end - 1, end);
    let member = Identifier {
        token: token(TokenType::Ident("len".to_owned()), "len", bracket),
        value: "len".to_owned(),
    };
    Statement::Let {
        token: token(TokenType::Let, "let", name.token.span),
        mutability: Mutability::Immutable,
        name: name.clone(),
        value: Expression::Cast {
            token: token(TokenType::As, "as", bracket),
            operand: Box::new(Expression::MemberAccess {
                token: token(TokenType::Dot, ".", bracket),
                object: Box::new(Expression::Identifier(attribute.target.clone())),
                member,
            }),
            target: parameter.param_type.clone(),
        },
        value_type: None,
    }
}
