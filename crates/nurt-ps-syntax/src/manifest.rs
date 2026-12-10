// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::manifest
// Responsibility:   Reader of PowerShell data files (module manifests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reader of PowerShell data files such as module manifests (`.psd1`).
//!
//! A data file holds one expression made only of literals: a hashtable, an
//! array, a string, a number, or one of `$true`, `$false` and `$null`.
//! [`parse_data`] reads such a file without running any code and rejects
//! every other construct (variables, operators, commands, sub-expressions,
//! script blocks, expandable strings), as `Test-ModuleManifest` and
//! `Import-PowerShellDataFile` do.

use crate::ast::{
    CommandBaseAst, ExpressionAst, PipelineBaseAst, StatementAst, StringConstantExpressionAst,
};
use crate::error::ParseError;
use crate::literal::Constant;
use crate::parser::parse_input;
use crate::position::Span;

/// A value of a data file.
#[derive(Clone, Debug, PartialEq)]
pub enum DataValue {
    /// `@{ Key = value; … }`; entries in source order, keys as text.
    Hashtable(Vec<(String, DataValue)>),
    /// `@( … )` or `a, b, c`.
    Array(Vec<DataValue>),
    /// A string without expansion, or a bare word.
    String(String),
    /// A number literal with its PowerShell type.
    Number(Constant),
    /// `$true` or `$false`.
    Bool(bool),
    /// `$null`.
    Null,
}

impl DataValue {
    /// The value of the entry `key` of a hashtable, compared without regard
    /// to case.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&DataValue> {
        match self {
            DataValue::Hashtable(entries) => entries
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(key))
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// The text of a string value.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            DataValue::String(text) => Some(text.as_str()),
            _ => None,
        }
    }
}

/// Creates the error of an expression that a manifest cannot hold.
fn reject(message: &str, span: Span) -> ParseError {
    ParseError::new("InvalidManifestExpression", message, span)
}

/// Reads the literal expression of a data file.
///
/// # Errors
///
/// Returns the first syntax error of the text, or an error with the
/// identifier `InvalidManifestExpression` for a construct that is not a
/// literal.
pub fn parse_data(source: &str) -> Result<DataValue, ParseError> {
    let script = parse_input(source);
    if let Some(error) = script.errors.first() {
        return Err(error.clone());
    }
    let block = &script.ast;
    let span = block.span;
    if block.param_block.is_some() || !block.using_statements.is_empty() {
        return Err(reject(
            "A data file cannot contain a param block or a using statement.",
            span,
        ));
    }
    let Some(end) = &block.end_block else {
        return Err(reject("The data file is empty.", span));
    };
    match end.statements.as_slice() {
        [statement] => convert_statement(statement),
        [] => Err(reject("The data file is empty.", span)),
        [_, second, ..] => Err(reject(
            "A data file must contain a single expression.",
            second.span(),
        )),
    }
}

/// Converts the statement of the manifest into a data value.
fn convert_statement(statement: &StatementAst) -> Result<DataValue, ParseError> {
    if let StatementAst::Pipeline(PipelineBaseAst::Pipeline(pipeline)) = statement
        && let [CommandBaseAst::Expression(element)] = pipeline.pipeline_elements.as_slice()
        && element.redirections.is_empty()
    {
        return convert(&element.expression);
    }
    Err(reject(
        "Only literal values are allowed in a data file.",
        statement.span(),
    ))
}

/// Returns the text of a hashtable key.
fn key_text(key: &ExpressionAst) -> Result<String, ParseError> {
    match key {
        ExpressionAst::StringConstant(StringConstantExpressionAst { value, .. }) => {
            Ok(value.clone())
        }
        ExpressionAst::Constant(constant) => Ok(constant.value.to_string()),
        other => Err(reject(
            "A hashtable key in a data file must be a string or a number.",
            other.span(),
        )),
    }
}

/// Converts the expression into a data value.
fn convert(expression: &ExpressionAst) -> Result<DataValue, ParseError> {
    match expression {
        ExpressionAst::StringConstant(text) => Ok(DataValue::String(text.value.clone())),
        ExpressionAst::Constant(number) => Ok(DataValue::Number(number.value.clone())),
        ExpressionAst::Variable(variable) => {
            let path = &variable.variable_path;
            if path.scope.is_none() && path.drive.is_none() && !variable.splatted {
                match path.name.to_ascii_lowercase().as_str() {
                    "true" => return Ok(DataValue::Bool(true)),
                    "false" => return Ok(DataValue::Bool(false)),
                    "null" => return Ok(DataValue::Null),
                    _ => {}
                }
            }
            Err(reject(
                "Variables other than $true, $false and $null are not allowed in a data file.",
                variable.span,
            ))
        }
        ExpressionAst::ArrayLiteral(array) => array
            .elements
            .iter()
            .map(convert)
            .collect::<Result<Vec<_>, _>>()
            .map(DataValue::Array),
        ExpressionAst::Array(array) => {
            let mut items = Vec::new();
            for statement in &array.sub_expression.statements {
                match convert_statement(statement)? {
                    DataValue::Array(inner) if array.sub_expression.statements.len() == 1 => {
                        items.extend(inner);
                    }
                    other => items.push(other),
                }
            }
            Ok(DataValue::Array(items))
        }
        ExpressionAst::Hashtable(table) => {
            let mut entries = Vec::new();
            for (key, value) in &table.key_value_pairs {
                entries.push((key_text(key)?, convert_statement(value)?));
            }
            Ok(DataValue::Hashtable(entries))
        }
        other => Err(reject(
            "Only literal values are allowed in a data file.",
            other.span(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{DataValue, parse_data};
    use crate::literal::Constant;

    /// Covers the case: reads a manifest.
    #[test]
    fn reads_a_manifest() {
        let source = "# comment\n@{\n  RootModule = 'M.psm1'\n  ModuleVersion = '1.2.3'\n  FunctionsToExport = @('A', 'B')\n  Count = 3\n  Enabled = $true\n  Missing = $null\n  PrivateData = @{ PSData = @{ Tags = 'x', 'y' } }\n}\n";
        let value = parse_data(source).unwrap_or(DataValue::Null);
        assert_eq!(
            value.get("rootmodule").and_then(DataValue::as_str),
            Some("M.psm1")
        );
        assert_eq!(
            value.get("FunctionsToExport"),
            Some(&DataValue::Array(vec![
                DataValue::String("A".to_owned()),
                DataValue::String("B".to_owned())
            ]))
        );
        assert_eq!(
            value.get("Count"),
            Some(&DataValue::Number(Constant::Int32(3)))
        );
        assert_eq!(value.get("Enabled"), Some(&DataValue::Bool(true)));
        assert_eq!(value.get("Missing"), Some(&DataValue::Null));
        let tags = value
            .get("PrivateData")
            .and_then(|data| data.get("PSData"))
            .and_then(|data| data.get("Tags"));
        assert_eq!(
            tags,
            Some(&DataValue::Array(vec![
                DataValue::String("x".to_owned()),
                DataValue::String("y".to_owned())
            ]))
        );
    }

    /// Covers the case: rejects variables commands and expressions.
    #[test]
    fn rejects_variables_commands_and_expressions() {
        for source in [
            "@{ A = $PSScriptRoot }",
            "@{ A = Get-Date }",
            "@{ A = 1 + 2 }",
            "@{ A = \"x$y\" }",
            "@{ A = { 1 } }",
            "1; 2",
        ] {
            let error = parse_data(source).err();
            assert_eq!(
                error.map(|e| e.id),
                Some("InvalidManifestExpression".to_owned()),
                "{source}"
            );
        }
    }

    /// Covers the case: reports syntax errors.
    #[test]
    fn reports_syntax_errors() {
        let error = parse_data("@{ A = ").err();
        assert!(error.is_some());
        assert!(parse_data("").is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
