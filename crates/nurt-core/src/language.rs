// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::language
// Responsibility:   Language front end assembled from the language crates.
// Dependencies:     nurt_bind, nurt_catalog, nurt_contracts, nurt_correct, nurt_help, nurt_syntax, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-11-28
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Language front end assembled from the language crates.
//!
//! [`LanguageFrontend`] implements [`Frontend`] over `nurt-syntax` (parsing and
//! printing), `nurt-correct` and `nurt-bind` (correction and binding to the
//! catalog) and `nurt-help` (descriptions and help). It holds the catalog and
//! the correction tables, which are loaded once.

use std::sync::Arc;

use nurt_bind::{BindContext, Catalog as BindCatalog, bind_with_correction};
use nurt_contracts::ast::AstDocument;
use nurt_contracts::bound::BoundDocument;
use nurt_contracts::config::Config;
use nurt_contracts::envelope::Language;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_correct::tables::{Tables, load_embedded};
use nurt_help::catalog::Catalog as HelpCatalog;
use nurt_help::describe::{Layer, Length, layer};
use nurt_help::help::{HelpQuery, TopicKind, render};
use nurt_help::variant::CatalogNames;
use nurt_syntax::fmt::convert;
use nurt_syntax::parse::{ParseOptions, parse};
use nurt_syntax::print::{PrintError, name_positional, print_keys_as_text, print_on_one_line};
use serde_json::json;

use crate::frontend::{Compiled, Corrected, Frontend, bound_hash};

/// Language front end of the executable.
#[derive(Debug)]
pub struct LanguageFrontend {
    bind_catalog: BindCatalog,
    tables: Tables,
}

/// Builds the internal error with the cause.
fn internal(what: &str, error: impl std::fmt::Display) -> Error {
    Error::new(ErrorCode::Internal, format!("{what}: {error}"))
}

impl LanguageFrontend {
    /// Loads the embedded catalog and the correction tables.
    ///
    /// # Errors
    ///
    /// Returns `E_INTERNAL` when the embedded data is invalid.
    pub fn new() -> Result<Self, Error> {
        let (index, files) = nurt_catalog::embedded_sources();
        let texts: Vec<&str> = files.iter().map(|(_, text)| *text).collect();
        let bind_catalog = BindCatalog::from_toml(index, &texts)
            .map_err(|error| internal("embedded catalog", error))?;
        let tables = load_embedded().map_err(|error| internal("correction tables", error))?;
        Ok(Self {
            bind_catalog,
            tables,
        })
    }

    /// The help catalog with the documentation compiled into the executable,
    /// loaded on first use.
    fn help_catalog(&self) -> Result<Arc<HelpCatalog>, Error> {
        HelpCatalog::embedded().map_err(|error| internal("embedded help", error))
    }

    /// Builds the outcome of the text for the variant.
    fn outcome(
        &self,
        text: &str,
        variant: Option<SyntaxVariant>,
        config: &Config,
    ) -> Result<nurt_bind::Outcome, Error> {
        bind_with_correction(
            text,
            variant.unwrap_or(config.syntax.variant),
            &self.bind_catalog,
            &self.tables,
            config,
            &bind_context(config),
        )
    }
}

/// Error of printing a program: a notation the variant cannot express is a
/// request the user can change, anything else is internal.
fn print_error(error: PrintError) -> Error {
    match error {
        PrintError::PositionalArgument { .. } | PrintError::UnnamedArgument { .. } => {
            Error::new(ErrorCode::Unsupported, error.to_string())
        }
        other => internal("printing", other),
    }
}

/// Context of binding for the host, with the call parameter `base` taken
/// from `scope.base` of the configuration of the request.
fn bind_context(config: &Config) -> BindContext {
    let context = BindContext::for_host();
    match config.scope.base.as_deref() {
        Some(base) => context.with_base(base),
        None => context,
    }
}

/// The topic of `help` without the quotes a program writes around it.
fn unquoted(topic: &str) -> &str {
    topic
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(topic)
}

/// Decodes a syntax tree `nurt-ast/1` from JSON with every check of the
/// format. A newer minor version is `E_AST_VERSION`. An unknown member, a
/// wrong type or a broken rule of the tree is `E_AST_SCHEMA`.
///
/// # Errors
///
/// Returns `E_AST_VERSION` or `E_AST_SCHEMA`.
pub fn decode_ast(value: serde_json::Value) -> Result<AstDocument, Error> {
    nurt_syntax::json::decode_surface_value(value).map_err(Error::from)
}

impl Frontend for LanguageFrontend {
    /// Binds the given parameters to the declared ones.
    fn bind_params(
        &self,
        declared: &[nurt_contracts::bound::BoundParam],
        given: Option<&serde_json::Map<String, serde_json::Value>>,
        config: &Config,
    ) -> Result<Vec<(String, nurt_contracts::bound::BoundExpr)>, Error> {
        nurt_bind::bind_params(&self.bind_catalog, &bind_context(config), declared, given)
            .map_err(nurt_bind::BindError::into_error)
    }

    /// Parses the text into a syntax tree.
    fn parse(
        &self,
        text: &str,
        variant: Option<SyntaxVariant>,
        config: &Config,
    ) -> Result<AstDocument, Error> {
        parse(
            text,
            variant.unwrap_or(config.syntax.variant),
            &ParseOptions::default(),
        )
        .map_err(Error::from)
    }

    /// Corrects the text and returns the syntax tree.
    fn correct(
        &self,
        text: &str,
        variant: Option<SyntaxVariant>,
        config: &Config,
    ) -> Result<Corrected, Error> {
        let outcome = self.outcome(text, variant, config)?;
        let ran = (!outcome.corrections.is_empty()).then_some(outcome.canonical);
        Ok(Corrected {
            ast: outcome.surface,
            corrections: outcome.corrections.into_iter().map(Into::into).collect(),
            ran,
        })
    }

    /// Binds the syntax tree into a bound document.
    fn bind(&self, ast: &AstDocument, config: &Config) -> Result<BoundDocument, Error> {
        // A tree given by the caller is checked as a decoded document is. The
        // version and the rules of the format (flag order, safe integers,
        // reserved words, spreads) come before binding.
        let value = serde_json::to_value(ast).map_err(|error| {
            Error::new(
                ErrorCode::AstSchema,
                format!("the syntax tree cannot be encoded as JSON: {error}"),
            )
        })?;
        decode_ast(value)?;
        nurt_bind::bind(ast, &self.bind_catalog, &bind_context(config)).map_err(Error::from)
    }

    /// Prints the syntax tree in the variant.
    fn print(&self, ast: &AstDocument, variant: SyntaxVariant) -> Result<String, Error> {
        if variant != SyntaxVariant::C {
            return print_keys_as_text(ast, variant).map_err(print_error);
        }
        let catalog = self.help_catalog()?;
        let named = name_positional(ast, &CatalogNames(&catalog)).map_err(print_error)?;
        print_keys_as_text(&named, variant).map_err(print_error)
    }

    /// Prints the syntax tree in the variant with every text literal on one line.
    fn print_on_one_line(
        &self,
        ast: &AstDocument,
        variant: SyntaxVariant,
    ) -> Result<String, Error> {
        if variant != SyntaxVariant::C {
            return print_on_one_line(ast, variant).map_err(print_error);
        }
        let catalog = self.help_catalog()?;
        let named = name_positional(ast, &CatalogNames(&catalog)).map_err(print_error)?;
        print_on_one_line(&named, variant).map_err(print_error)
    }

    /// Formats the text in the target variant.
    fn format(
        &self,
        text: &str,
        from: Option<SyntaxVariant>,
        to: Option<SyntaxVariant>,
        config: &Config,
    ) -> Result<String, Error> {
        let from = from.unwrap_or(config.syntax.variant);
        let to = to.unwrap_or(config.syntax.variant);
        let formatted = if to == SyntaxVariant::C {
            let catalog = self.help_catalog()?;
            convert(text, from, to, Some(&CatalogNames(&catalog)))
        } else {
            convert(text, from, to, None)
        };
        formatted.map_err(Error::from)
    }

    /// Describes the subject in the language.
    fn describe(&self, subject: &str, language: Language) -> Result<serde_json::Value, Error> {
        let catalog = self.help_catalog()?;
        let (kind, name) = match subject {
            "" | "core" => (Layer::Core, ""),
            name if catalog.group(name).is_some() => (Layer::Group, name),
            name => (Layer::Reference, name),
        };
        let description = layer(&catalog, kind, name, language, Length::Default)?;
        Ok(json!({
            "text": description.text,
            "tokens": description.tokens,
            "estimate": description.estimate,
        }))
    }

    /// Returns the help for the topic.
    fn help(&self, topic: &str, language: Language) -> Result<String, Error> {
        self.help_query(topic, None, None, language)
    }

    /// Queries the help of the topic and the kind.
    fn help_query(
        &self,
        topic: &str,
        kind: Option<&str>,
        examples: Option<usize>,
        language: Language,
    ) -> Result<String, Error> {
        let topic = unquoted(topic.trim());
        let mut query = if topic.is_empty() {
            HelpQuery::new()
        } else {
            HelpQuery::topic(topic)
        };
        if let Some(name) = kind {
            let kind = TopicKind::from_name(name).ok_or_else(|| {
                Error::new(
                    ErrorCode::UnknownName,
                    format!("`{name}` is not a kind of help topic"),
                )
            })?;
            query = query.with_kind(kind);
        }
        if let Some(count) = examples {
            query = query.with_examples(count);
        }
        let catalog = self.help_catalog()?;
        render(&query.with_language(language), &catalog).map(|help| help.body)
    }

    /// Compiles the text into a bound document.
    fn compile(
        &self,
        text: &str,
        variant: Option<SyntaxVariant>,
        config: &Config,
    ) -> Result<Compiled, Error> {
        let outcome = self.outcome(text, variant, config)?;
        let ran = (!outcome.corrections.is_empty()).then_some(outcome.canonical);
        let hash = bound_hash(&outcome.bound);
        Ok(Compiled {
            bound: outcome.bound,
            ast_hash: hash,
            corrections: outcome.corrections.into_iter().map(Into::into).collect(),
            ran,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: quotes around a help topic are removed.
    #[test]
    fn quotes_around_a_help_topic_are_removed() {
        assert_eq!(unquoted("\"commands\""), "commands");
        assert_eq!(unquoted("commands"), "commands");
        assert_eq!(unquoted("\""), "\"");
        assert_eq!(unquoted("\"\""), "");
    }

    /// Covers the case: format to variant c names bare flags and the arguments of conditions.
    #[test]
    fn format_to_variant_c_names_bare_flags_and_the_arguments_of_conditions() {
        let frontend = LanguageFrontend::new().unwrap();
        let config = Config::default();
        let to_c = |text: &str| {
            frontend
                .format(
                    text,
                    Some(SyntaxVariant::A),
                    Some(SyntaxVariant::C),
                    &config,
                )
                .unwrap()
        };
        let flag = to_c("sysctl.set \"net.ipv4.ip_forward\" \"1\" persistent\n");
        assert!(flag.contains("persistent=true"), "{flag}");
        let preview = to_c("remove \"/srv/a\" preview\n");
        assert!(preview.contains("preview=true"), "{preview}");
        let condition = to_c("when (find \"/srv\" |> first 1).count > 0 {\n    info \"/srv\"\n}\n");
        assert!(condition.contains("first count=1"), "{condition}");
        assert!(condition.contains("find path=\"/srv\""), "{condition}");
    }

    /// Covers the case: help answers a quoted topic with the embedded documentation.
    #[test]
    fn help_answers_a_quoted_topic_with_the_embedded_documentation() {
        let frontend = LanguageFrontend::new().unwrap();
        let commands = frontend.help("\"commands\"", Language::En).unwrap();
        assert!(commands.contains("program.catalog — "));
        let page = frontend.help("replace", Language::En).unwrap();
        assert!(page.contains("examples:"));
    }

    /// Covers the case: help query honours the kind and the number of examples.
    #[test]
    fn help_query_honours_the_kind_and_the_number_of_examples() {
        let frontend = LanguageFrontend::new().unwrap();
        let plain = frontend.help("replace", Language::En).unwrap();
        let typed = frontend
            .help_query("replace", Some("command"), None, Language::En)
            .unwrap();
        assert_eq!(typed, plain);
        let none = frontend
            .help_query("replace", Some("command"), Some(0), Language::En)
            .unwrap();
        assert!(
            none.len() < plain.len(),
            "zero examples must shorten the page"
        );
        assert!(
            frontend
                .help_query("replace", Some("error"), None, Language::En)
                .is_err(),
            "a command is not an error code"
        );
        assert!(
            frontend
                .help_query("replace", Some("page"), None, Language::En)
                .is_err()
        );
    }

    /// Covers the case: a relative path binds against the base of the configuration.
    #[test]
    fn a_relative_path_binds_against_the_base_of_the_configuration() {
        let frontend = LanguageFrontend::new().unwrap();
        let mut config = Config::default();
        let error = frontend
            .compile("read \"c.toml\"", None, &config)
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::PathRelative);
        config.scope.base = Some("/srv/app".to_owned());
        let compiled = frontend.compile("read \"c.toml\"", None, &config).unwrap();
        let bound = serde_json::to_string(&compiled.bound).unwrap();
        assert!(bound.contains("/srv/app/c.toml"), "{bound}");
    }

    /// Covers the case: describe of a group uses the documentation.
    #[test]
    fn describe_of_a_group_uses_the_documentation() {
        let frontend = LanguageFrontend::new().unwrap();
        let described = frontend.describe("core", Language::Pl).unwrap();
        assert!(
            described["text"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
