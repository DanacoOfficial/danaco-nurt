// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::recipe::store
// Responsibility:   Files of the saved recipes and the rules of their names and locations.
// Dependencies:     nurt_contracts, serde, toml
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Files of the saved recipes and the rules of their names and locations.
//!
//! A recipe file is a TOML document `nurt-recipes/1`: the key `format` and one
//! table `[recipe.<name>]` for each recipe, with the keys `program` and
//! `description`. The file is written whole by the `recipe` command, with the
//! recipes in the order of their names, so that it reads well and compares
//! well in a repository.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use nurt_contracts::error::{Error, ErrorCode, Stage};
use serde::Deserialize;

/// Value of the key `format` of a recipe file.
pub(crate) const FORMAT: &str = "nurt-recipes/1";

/// Name of the recipe file of a project.
pub(crate) const PROJECT_FILE: &str = ".nurt.recipes.toml";

/// Name of the recipe file of the account, in the configuration directory.
pub(crate) const ACCOUNT_FILE: &str = "recipes.toml";

/// Longest name of a recipe.
pub(crate) const MAX_NAME: usize = 64;

/// Largest program of a recipe, in bytes.
pub(crate) const MAX_PROGRAM_BYTES: usize = 65_536;

/// Longest description of a recipe, in characters.
pub(crate) const MAX_DESCRIPTION: usize = 200;

/// Largest recipe file that is read, in bytes.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// Where a recipe is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Scope {
    /// The file of the project, next to its sources.
    Project,
    /// The file of the account, in the configuration directory.
    Account,
}

impl Scope {
    /// Name of the scope as the catalog writes it.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Account => "account",
        }
    }

    /// The scope that a catalog value names.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "project" => Some(Self::Project),
            "account" => Some(Self::Account),
            _ => None,
        }
    }
}

/// One saved recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Recipe {
    /// Name of the recipe.
    pub(crate) name: String,
    /// What the recipe does, in one line.
    pub(crate) description: Option<String>,
    /// The program of the recipe, as text.
    pub(crate) program: String,
}

impl Recipe {
    /// First line of the program that holds text, trimmed.
    pub(crate) fn first_line(&self) -> String {
        self.program
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or_default()
            .to_owned()
    }
}

/// The recipes of one file, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RecipeFile {
    /// Recipes in the order of their names.
    pub(crate) recipes: BTreeMap<String, Recipe>,
}

/// A recipe with the place it was found in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// Scope of the file.
    pub(crate) scope: Scope,
    /// The file.
    pub(crate) file: PathBuf,
    /// The recipe.
    pub(crate) recipe: Recipe,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    format: String,
    #[serde(default)]
    recipe: BTreeMap<String, RawRecipe>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRecipe {
    program: String,
    #[serde(default)]
    description: Option<String>,
}

/// Error of a recipe file or of a recipe, with the repair a caller can make.
pub(crate) fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message).with_stage(Stage::Bind)
}

/// Checks the name of a recipe: lower-case letters, digits, `-` and `_`, at
/// most [`MAX_NAME`] characters, starting with a letter or a digit. A name
/// never holds a path separator or a dot.
///
/// # Errors
///
/// `E_INVALID_VALUE` with the rule when the name does not follow it.
pub(crate) fn check_name(name: &str) -> Result<(), Error> {
    let valid = !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if valid {
        return Ok(());
    }
    Err(invalid(format!(
        "`{name}` is not a recipe name: use lower-case letters, digits, `-` and `_`, starting \
         with a letter or a digit, at most {MAX_NAME} characters"
    ))
    .with_found(name)
    .with_problem("recipe_name"))
}

/// Checks the program and the description of a recipe before it is saved.
///
/// # Errors
///
/// `E_INVALID_VALUE` when the program is empty or too large, or when the
/// description has more than one line or is too long.
pub(crate) fn check_content(program: &str, description: Option<&str>) -> Result<(), Error> {
    if program.trim().is_empty() {
        return Err(
            invalid("the program of a recipe is empty; give the text of a program")
                .with_problem("recipe_program"),
        );
    }
    if program.len() > MAX_PROGRAM_BYTES {
        return Err(invalid(format!(
            "the program of a recipe is {} bytes, the most is {MAX_PROGRAM_BYTES}",
            program.len()
        ))
        .with_problem("recipe_program"));
    }
    if let Some(text) = description
        && (text.contains(['\n', '\r']) || text.chars().count() > MAX_DESCRIPTION)
    {
        return Err(invalid(format!(
            "the description of a recipe is one line of at most {MAX_DESCRIPTION} characters"
        ))
        .with_problem("recipe_description"));
    }
    Ok(())
}

/// Parses the text of a recipe file.
///
/// # Errors
///
/// `E_FORMAT` naming `path` when the text is not a recipe file of the
/// supported format or a recipe name or program is not valid.
pub(crate) fn parse(text: &str, path: &Path) -> Result<RecipeFile, Error> {
    let broken = |message: String| {
        Error::new(
            ErrorCode::Format,
            format!("the recipe file `{}` {message}", path.display()),
        )
        .with_found(path.display().to_string())
    };
    let raw: RawFile = toml::from_str(text)
        .map_err(|error| broken(format!("is not valid: {}", one_line(&error.to_string()))))?;
    if raw.format != FORMAT {
        return Err(broken(format!(
            "has the format `{}`; this version reads `{FORMAT}`",
            raw.format
        )));
    }
    let mut recipes = BTreeMap::new();
    for (name, entry) in raw.recipe {
        check_name(&name)
            .map_err(|error| broken(format!("holds a bad name: {}", error.message)))?;
        check_content(&entry.program, entry.description.as_deref())
            .map_err(|error| broken(format!("holds a bad recipe `{name}`: {}", error.message)))?;
        recipes.insert(
            name.clone(),
            Recipe {
                name,
                description: entry.description.filter(|text| !text.is_empty()),
                program: entry.program,
            },
        );
    }
    Ok(RecipeFile { recipes })
}

/// Joins the words of the text into a single line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text of a recipe file: a header comment, the format and one table for
/// each recipe in the order of the names.
pub(crate) fn render(file: &RecipeFile) -> String {
    let mut text = String::from(
        "# Recipes of Danaco Nurt: programs saved under a name and run with `recipe`.\n\
         # The command `recipe` writes this file whole; text written by hand outside the\n\
         # tables below is not kept.\n",
    );
    text.push_str(&format!("format = \"{FORMAT}\"\n"));
    for recipe in file.recipes.values() {
        text.push_str(&format!("\n[recipe.{}]\n", recipe.name));
        if let Some(description) = &recipe.description {
            text.push_str(&format!(
                "description = {}\n",
                toml::Value::String(description.clone())
            ));
        }
        text.push_str(&format!("program = {}\n", program_literal(&recipe.program)));
    }
    text
}

/// The TOML form of a program: a multi-line literal string when the program
/// allows it, so that the file shows the program as it is written, and a
/// basic string with escapes otherwise.
fn program_literal(program: &str) -> String {
    let plain = !program.contains("'''")
        && !program.ends_with('\'')
        && !program
            .chars()
            .any(|c| c == '\r' || (c.is_control() && c != '\n' && c != '\t'));
    if plain && program.contains('\n') {
        format!("'''\n{program}'''")
    } else {
        toml::Value::String(program.to_owned()).to_string()
    }
}

/// Reads a recipe file; `None` when it does not exist.
///
/// # Errors
///
/// `E_IO` when the file cannot be read, `E_LIMIT` when it is too large and
/// `E_FORMAT` when it is not a valid recipe file.
pub(crate) fn load(path: &Path) -> Result<Option<RecipeFile>, Error> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error(path, &error)),
    };
    if metadata.len() > MAX_FILE_BYTES {
        return Err(Error::new(
            ErrorCode::Limit,
            format!(
                "the recipe file `{}` is {} bytes, the most read is {MAX_FILE_BYTES}",
                path.display(),
                metadata.len()
            ),
        ));
    }
    let text = std::fs::read_to_string(path).map_err(|error| io_error(path, &error))?;
    parse(&text, path).map(Some)
}

/// Builds the input and output error of the path.
fn io_error(path: &Path, error: &std::io::Error) -> Error {
    Error::new(
        ErrorCode::Io,
        format!(
            "the recipe file `{}` cannot be read: {error}",
            path.display()
        ),
    )
}

/// Where the recipe files of a call are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Locations {
    /// Directory of the files of the account; `None` when the engine reads
    /// no configuration files of the account.
    pub(crate) account_dir: Option<PathBuf>,
    /// Base directory of the call.
    pub(crate) base: Option<PathBuf>,
    /// Directory of the project file `.nurt.toml` that applies to the call.
    pub(crate) config_dir: Option<PathBuf>,
}

impl Locations {
    /// The recipe file of the account.
    pub(crate) fn account_file(&self) -> Option<PathBuf> {
        self.account_dir.as_ref().map(|dir| dir.join(ACCOUNT_FILE))
    }

    /// The nearest recipe file of the project: the file in the base
    /// directory or in the nearest directory above it that has one.
    pub(crate) fn project_file(&self) -> Option<PathBuf> {
        self.base
            .as_deref()?
            .ancestors()
            .map(|dir| dir.join(PROJECT_FILE))
            .find(|file| file.is_file())
    }

    /// The recipe file in which `scope` keeps a new recipe: the nearest file
    /// that exists, else a file next to the project file `.nurt.toml`, else
    /// a file in the base directory.
    ///
    /// # Errors
    ///
    /// `E_MISSING_PARAM` with the repair when the call has no base directory
    /// for the project, and `E_CONFIG` when the engine has no directory of
    /// the account.
    pub(crate) fn file_for_write(&self, scope: Scope) -> Result<PathBuf, Error> {
        match scope {
            Scope::Account => self.account_file().ok_or_else(no_account_directory),
            Scope::Project => self
                .project_file()
                .or_else(|| {
                    self.config_dir
                        .as_ref()
                        .or(self.base.as_ref())
                        .map(|dir| dir.join(PROJECT_FILE))
                })
                .ok_or_else(no_base),
        }
    }

    /// The file of `scope` that exists, when there is one.
    pub(crate) fn existing_file(&self, scope: Scope) -> Option<PathBuf> {
        match scope {
            Scope::Project => self.project_file(),
            Scope::Account => self.account_file().filter(|file| file.is_file()),
        }
    }

    /// Every recipe of `scope`, or of both scopes, in the order project
    /// before account and by name.
    ///
    /// # Errors
    ///
    /// The errors of [`load`].
    pub(crate) fn all(&self, scope: Option<Scope>) -> Result<Vec<Found>, Error> {
        let mut found = Vec::new();
        for current in [Scope::Project, Scope::Account] {
            if scope.is_some_and(|wanted| wanted != current) {
                continue;
            }
            let Some(file) = self.existing_file(current) else {
                continue;
            };
            if let Some(content) = load(&file)? {
                found.extend(content.recipes.into_values().map(|recipe| Found {
                    scope: current,
                    file: file.clone(),
                    recipe,
                }));
            }
        }
        Ok(found)
    }

    /// The recipe `name`; the project before the account unless `scope`
    /// names one.
    ///
    /// # Errors
    ///
    /// `E_NOT_FOUND` with the names that exist when no file has the recipe,
    /// and the errors of [`load`].
    pub(crate) fn find(&self, name: &str, scope: Option<Scope>) -> Result<Found, Error> {
        let all = self.all(scope)?;
        if let Some(found) = all.iter().find(|found| found.recipe.name == name) {
            return Ok(found.clone());
        }
        let known: Vec<String> = all.into_iter().map(|found| found.recipe.name).collect();
        let mut error = Error::new(ErrorCode::NotFound, format!("there is no recipe `{name}`"))
            .with_stage(Stage::Read)
            .with_found(name)
            .with_problem("recipe_not_found")
            .with_fix("recipe list");
        if !known.is_empty() {
            error = error.with_expected(serde_json::json!(known));
        }
        Err(error)
    }
}

/// Builds the error of a project recipe without a base directory.
fn no_base() -> Error {
    Error::new(
        ErrorCode::MissingParam,
        "a recipe of the project needs a base directory; give the call parameter `base` or save \
         the recipe in the account with `scope: account`",
    )
    .with_stage(Stage::Bind)
    .with_problem("recipe_base")
}

/// Builds the error of an engine without an account directory.
fn no_account_directory() -> Error {
    Error::new(
        ErrorCode::Config,
        "this engine has no configuration directory of the account; save the recipe in the \
         project with `scope: project`",
    )
    .with_stage(Stage::Bind)
    .with_problem("recipe_account")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates the recipe for the tests.
    fn recipe(name: &str, description: Option<&str>, program: &str) -> Recipe {
        Recipe {
            name: name.to_owned(),
            description: description.map(str::to_owned),
            program: program.to_owned(),
        }
    }

    /// Creates the recipe file from the recipes for the tests.
    fn file_of(recipes: Vec<Recipe>) -> RecipeFile {
        RecipeFile {
            recipes: recipes
                .into_iter()
                .map(|recipe| (recipe.name.clone(), recipe))
                .collect(),
        }
    }

    /// Covers the case: names are lower case words without separators of paths.
    #[test]
    fn names_are_lower_case_words_without_separators_of_paths() {
        for name in ["build", "a", "run-tests", "v2_check", "0day"] {
            assert!(check_name(name).is_ok(), "{name}");
        }
        let too_long = "x".repeat(MAX_NAME + 1);
        for name in [
            "",
            "Build",
            "a/b",
            "a\\b",
            "..",
            "a.b",
            "-a",
            "_a",
            "a b",
            "za\u{17c}\u{f3}\u{142}\u{107}",
            too_long.as_str(),
        ] {
            assert!(check_name(name).is_err(), "{name}");
        }
        assert!(check_name(&"x".repeat(MAX_NAME)).is_ok());
    }

    /// Covers the case: content needs a program and one line of description.
    #[test]
    fn content_needs_a_program_and_one_line_of_description() {
        assert!(check_content("count", None).is_ok());
        assert!(check_content("  \n", None).is_err());
        assert!(check_content("count", Some("a\nb")).is_err());
        assert!(check_content("count", Some(&"d".repeat(MAX_DESCRIPTION + 1))).is_err());
        assert!(check_content(&"x".repeat(MAX_PROGRAM_BYTES + 1), None).is_err());
    }

    /// Covers the case: a file is written and read back without loss.
    #[test]
    fn a_file_is_written_and_read_back_without_loss() {
        let file = file_of(vec![
            recipe(
                "one-line",
                Some("Counts the files."),
                "find \"/srv\" |> count",
            ),
            recipe(
                "many-lines",
                None,
                "find \"/srv\" glob: \"*.rs\"\n  |> filter size > 1kb\n  |> count\n",
            ),
            recipe(
                "quotes",
                Some("Has \"quotes\" and a \\ slash."),
                "x = '''\nlast'",
            ),
            recipe("tabs", None, "a\tb\n\tc"),
            recipe("crlf", None, "a\r\nb"),
        ]);
        let text = render(&file);
        let back = parse(&text, Path::new("/home/user/recipes.toml")).unwrap();
        assert_eq!(back, file, "{text}");
    }

    /// Covers the case: the file shows a program as it is written.
    #[test]
    fn the_file_shows_a_program_as_it_is_written() {
        let file = file_of(vec![recipe(
            "two",
            Some("Two lines."),
            "read \"a\"\n|> count\n",
        )]);
        let text = render(&file);
        assert!(text.contains("[recipe.two]\ndescription = "), "{text}");
        assert!(
            text.contains("program = '''\nread \"a\"\n|> count\n'''\n"),
            "{text}"
        );
        assert!(text.starts_with("# Recipes of Danaco Nurt"));
        assert!(text.contains("format = \"nurt-recipes/1\"\n"));
    }

    /// Covers the case: recipes are written in the order of their names.
    #[test]
    fn recipes_are_written_in_the_order_of_their_names() {
        let file = file_of(vec![recipe("b", None, "count"), recipe("a", None, "count")]);
        let text = render(&file);
        assert!(text.find("[recipe.a]").unwrap() < text.find("[recipe.b]").unwrap());
    }

    /// Covers the case: a file with another format or unknown keys is refused with its path.
    #[test]
    fn a_file_with_another_format_or_unknown_keys_is_refused_with_its_path() {
        let path = Path::new("/home/user/recipes.toml");
        let other = parse("format = \"nurt-recipes/2\"\n", path).unwrap_err();
        assert_eq!(other.code(), ErrorCode::Format);
        assert!(other.message.contains("/home/user/recipes.toml"));
        assert!(other.message.contains("nurt-recipes/2"));
        let unknown = parse(
            "format = \"nurt-recipes/1\"\n[recipe.a]\nprogram = \"count\"\nextra = 1\n",
            path,
        )
        .unwrap_err();
        assert_eq!(unknown.code(), ErrorCode::Format);
        let bad_name = parse(
            "format = \"nurt-recipes/1\"\n[recipe.\"A/b\"]\nprogram = \"count\"\n",
            path,
        )
        .unwrap_err();
        assert!(bad_name.message.contains("bad name"));
        assert!(parse("not toml [", path).is_err());
    }

    /// Covers the case: the first line is the first line that holds text.
    #[test]
    fn the_first_line_is_the_first_line_that_holds_text() {
        assert_eq!(
            recipe("a", None, "\n  find \"/srv\"\n|> count").first_line(),
            "find \"/srv\""
        );
    }

    /// Covers the case: locations prefer the project and find the nearest file.
    #[test]
    fn locations_prefer_the_project_and_find_the_nearest_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let deep = root.join("a/b");
        std::fs::create_dir_all(&deep).unwrap();
        let account = dir.path().join("config");
        std::fs::create_dir_all(&account).unwrap();
        let both = |name: &str, program: &str| render(&file_of(vec![recipe(name, None, program)]));
        std::fs::write(root.join(PROJECT_FILE), both("shared", "count")).unwrap();
        std::fs::write(account.join(ACCOUNT_FILE), both("shared", "first")).unwrap();
        let locations = Locations {
            account_dir: Some(account.clone()),
            base: Some(deep.clone()),
            config_dir: None,
        };
        let found = locations.find("shared", None).unwrap();
        assert_eq!(found.scope, Scope::Project);
        assert_eq!(found.recipe.program, "count");
        let account_copy = locations.find("shared", Some(Scope::Account)).unwrap();
        assert_eq!(account_copy.recipe.program, "first");
        let error = locations.find("missing", None).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
        assert_eq!(locations.all(None).unwrap().len(), 2);
        assert_eq!(locations.all(Some(Scope::Account)).unwrap().len(), 1);
    }

    /// Covers the case: a new project file is placed by the project file or by the base.
    #[test]
    fn a_new_project_file_is_placed_by_the_project_file_or_by_the_base() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("work");
        let config = dir.path().join("project");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(&config).unwrap();
        let by_config = Locations {
            account_dir: None,
            base: Some(base.clone()),
            config_dir: Some(config.clone()),
        };
        assert_eq!(
            by_config.file_for_write(Scope::Project).unwrap(),
            config.join(PROJECT_FILE)
        );
        let by_base = Locations {
            account_dir: None,
            base: Some(base.clone()),
            config_dir: None,
        };
        assert_eq!(
            by_base.file_for_write(Scope::Project).unwrap(),
            base.join(PROJECT_FILE)
        );
        assert_eq!(
            by_base.file_for_write(Scope::Account).unwrap_err().code(),
            ErrorCode::Config
        );
        assert_eq!(
            Locations::default()
                .file_for_write(Scope::Project)
                .unwrap_err()
                .code(),
            ErrorCode::MissingParam
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
