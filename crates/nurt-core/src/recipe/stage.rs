// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::recipe::stage
// Responsibility:   The command `recipe`: save, list, show and remove saved programs.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command `recipe`: save, list, show and remove saved programs.
//!
//! `list` and `show` read. `save` and `remove` change one recipe file through
//! the transaction of the operation log, so `undo` restores the file as
//! it was. The action `run` never runs here: the engine replaces a call of
//! `recipe` with `action: run` by the program of the recipe before it plans
//! the program, so that the program runs exactly as if it had been given
//! directly. A call of `run` that reaches this stage stands inside a larger
//! program, which the engine does not accept.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_contracts::config::Config;
use nurt_contracts::error::{Error, ErrorCode, Result, Stage};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::log::{
    Expect, Mutation, MutationTx, TargetAction, TargetIndex, TargetPath, TargetSpec,
};
use nurt_contracts::record::{Effect, EffectStatus};
use nurt_contracts::report::{Change, ChangeAction};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use super::store::{self, Found, Locations, Recipe, RecipeFile, Scope, check_content, check_name};
use crate::frontend::Frontend;

/// Name of the command.
pub(crate) const COMMAND: &str = "recipe";

/// Permission bits of a directory created for the file of the account.
const DIRECTORY_MODE: u32 = 0o700;

/// Stages of the command `recipe`.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(RecipeCommand)]
}

/// Operation chosen by the parameter `action`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Keep a program under a name.
    Save,
    /// List the saved recipes.
    List,
    /// Show the program of one recipe.
    Show,
    /// Run the program of one recipe.
    Run,
    /// Delete a recipe.
    Remove,
}

impl Action {
    /// Name of the action as the catalog writes it.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Save => "save",
            Self::List => "list",
            Self::Show => "show",
            Self::Run => "run",
            Self::Remove => "remove",
        }
    }

    /// Parses the action from the text.
    fn parse(text: &str) -> Option<Self> {
        [Self::Save, Self::List, Self::Show, Self::Run, Self::Remove]
            .into_iter()
            .find(|action| action.as_str() == text)
    }

    /// Reports whether the action only reads.
    const fn is_read(self) -> bool {
        matches!(self, Self::List | Self::Show)
    }
}

/// The command `recipe`.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RecipeCommand;

impl StageImpl for RecipeCommand {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the stage and returns its static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let action = action_of(args)?;
        scope_of(args)?;
        if action != Action::List && given(args, "name") {
            if let Some(name) = text_of(args, "name")? {
                check_name(&name)?;
            }
        } else if action != Action::List {
            return Err(missing(action, "name"));
        }
        if action == Action::Save {
            if !given(args, "program") {
                return Err(missing(action, "program"));
            }
            if let Some(program) = text_of(args, "program")? {
                check_content(&program, text_of(args, "description")?.as_deref())?;
            }
        }
        Ok(StaticInfo::default())
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

/// Whether the call gave a value, or an expression that gives one later.
fn given(args: &BoundArgs, name: &str) -> bool {
    args.expr(name).is_some() || args.value(name).is_some_and(|value| !value.is_null())
}

/// Builds the error of a missing recipe.
fn missing(action: Action, name: &str) -> Error {
    Error::new(
        ErrorCode::MissingParam,
        format!(
            "`recipe` with `action: {}` needs a value for `{name}`",
            action.as_str()
        ),
    )
    .with_stage(Stage::Bind)
}

/// Builds the error of an argument of a wrong type.
fn type_error(name: &str, expected: &str, found: &Value) -> Error {
    Error::new(
        ErrorCode::Type,
        format!(
            "`recipe` expects {expected} for `{name}`, not {}",
            found.type_name()
        ),
    )
}

/// Returns the action given in the arguments.
fn action_of(args: &BoundArgs) -> Result<Action> {
    match args.value("action") {
        Some(Value::Enum(text) | Value::Text(text)) => Action::parse(text).ok_or_else(|| {
            Error::new(
                ErrorCode::UnknownValue,
                format!("`{text}` is not an action of `recipe`"),
            )
            .with_expected(serde_json::json!(["save", "list", "show", "run", "remove"]))
        }),
        None | Some(Value::Null) => Err(Error::new(
            ErrorCode::MissingParam,
            "`recipe` needs an action: save, list, show, run or remove",
        )
        .with_stage(Stage::Bind)
        .with_expected(serde_json::json!(["save", "list", "show", "run", "remove"]))),
        Some(other) => Err(type_error("action", "an action word", other)),
    }
}

/// Returns the text of the argument with the name.
fn text_of(args: &BoundArgs, name: &str) -> Result<Option<String>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Text(text) | Value::Enum(text)) => Ok(Some(text.clone())),
        Some(other) => Err(type_error(name, "text", other)),
    }
}

/// Returns the scope given in the arguments.
fn scope_of(args: &BoundArgs) -> Result<Option<Scope>> {
    match text_of(args, "scope")? {
        None => Ok(None),
        Some(text) => Scope::parse(&text).map(Some).ok_or_else(|| {
            Error::new(
                ErrorCode::UnknownValue,
                format!("`{text}` is not a scope of a recipe"),
            )
            .with_expected(serde_json::json!(["project", "account"]))
        }),
    }
}

/// Returns the name of the recipe for the action.
fn name_of(args: &BoundArgs, action: Action) -> Result<String> {
    let name = text_of(args, "name")?.ok_or_else(|| missing(action, "name"))?;
    check_name(&name)?;
    Ok(name)
}

/// Returns the locations of the recipes.
fn locations(ctx: &ExecCtx) -> Result<Arc<Locations>> {
    ctx.extensions().get::<Locations>().ok_or_else(|| {
        Error::new(
            ErrorCode::StageFailed,
            "the execution has no locations of the recipe files",
        )
    })
}

impl ReadStage for RecipeCommand {
    /// Runs the stage and returns its output.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let action = action_of(args)?;
        let scope = scope_of(args)?;
        let places = locations(ctx)?;
        let records = match action {
            Action::List => list(&places, scope)?,
            Action::Show => {
                let name = name_of(args, action)?;
                vec![show(&places.find(&name, scope)?)]
            }
            other => return Err(not_a_read(other)),
        };
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// Builds the error of an action that is not a read.
fn not_a_read(action: Action) -> Error {
    Error::new(
        ErrorCode::StageFailed,
        format!("`recipe` with `action: {}` is not a read", action.as_str()),
    )
}

/// One record for each recipe: the project before the account, by name. A
/// recipe of the account that a recipe of the project of the same name hides
/// is marked `shadowed`.
fn list(places: &Locations, scope: Option<Scope>) -> Result<Vec<Record>> {
    let found = places.all(scope)?;
    let projects: Vec<&str> = found
        .iter()
        .filter(|item| item.scope == Scope::Project)
        .map(|item| item.recipe.name.as_str())
        .collect();
    Ok(found
        .iter()
        .map(|item| {
            let shadowed =
                item.scope == Scope::Account && projects.contains(&item.recipe.name.as_str());
            Record::new(RecordKind::Map)
                .with("name", Value::Text(item.recipe.name.clone()))
                .with("scope", Value::Text(item.scope.as_str().to_owned()))
                .with("description", optional(item.recipe.description.as_deref()))
                .with("first_line", Value::Text(item.recipe.first_line()))
                .with("shadowed", Value::Bool(shadowed))
        })
        .collect())
}

/// Converts the optional text into a value.
fn optional(text: Option<&str>) -> Value {
    text.map_or(Value::Null, |text| Value::Text(text.to_owned()))
}

/// Builds the record that shows the recipe.
fn show(found: &Found) -> Record {
    Record::new(RecordKind::Map)
        .with("name", Value::Text(found.recipe.name.clone()))
        .with("scope", Value::Text(found.scope.as_str().to_owned()))
        .with("description", optional(found.recipe.description.as_deref()))
        .with("file", Value::Text(found.file.display().to_string()))
        .with("program", Value::Text(found.recipe.program.clone()))
}

/// How a recipe file is changed by one call.
struct FileChange {
    /// The file.
    path: PathBuf,
    /// Directories above the file that do not exist, outermost first.
    dirs: Vec<PathBuf>,
    /// New content; `None` removes the file.
    content: Option<Vec<u8>>,
    /// Whether the file exists now.
    existed: bool,
    /// Result record.
    effect: Effect,
}

impl EffectStage for RecipeCommand {
    /// Plans the change of the recipe.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let action = action_of(args)?;
        let change = match action {
            Action::Save => plan_save(args, ctx)?,
            Action::Remove => plan_remove(args, ctx)?,
            Action::Run => return Err(run_inside_program()),
            other => return Err(not_a_change(other)),
        };
        let mut plan = EffectPlan::new();
        let kind = match (change.existed, change.content.is_some()) {
            (false, _) => ChangeAction::Create,
            (true, true) => ChangeAction::Modify,
            (true, false) => ChangeAction::Delete,
        };
        plan.changes
            .push(Change::new(change.path.display().to_string(), kind));
        plan.preview.push(Record::from(change.effect.clone()));
        Ok(plan.with_state(change))
    }

    /// Applies the planned change of the recipe.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let change: FileChange = plan.take_state().ok_or_else(|| {
            Error::new(ErrorCode::StageFailed, "the plan of `recipe` has no change")
        })?;
        let mut targets = Vec::with_capacity(change.dirs.len() + 1);
        for dir in &change.dirs {
            targets.push(target(dir, TargetAction::Create, Expect::Absent)?);
        }
        let (action, expect) = match (&change.content, change.existed) {
            (Some(_), false) => (TargetAction::Create, Expect::Absent),
            (Some(_), true) => (TargetAction::Modify, Expect::Unchecked),
            (None, _) => (TargetAction::Delete, Expect::Unchecked),
        };
        targets.push(target(&change.path, action, expect)?);
        tx.preserve(&targets)?;
        for index in 0..change.dirs.len() {
            tx.apply(
                TargetIndex(u32::try_from(index).unwrap_or(u32::MAX)),
                Mutation::CreateDir {
                    mode: DIRECTORY_MODE,
                },
            )?;
        }
        let file_index = TargetIndex(u32::try_from(change.dirs.len()).unwrap_or(u32::MAX));
        match change.content {
            Some(bytes) => tx.apply(file_index, Mutation::WriteBytes(bytes))?,
            None => tx.apply(file_index, Mutation::Remove)?,
        };
        let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::once(
            Record::from(change.effect),
        )));
        outcome.changes = plan.changes;
        Ok(outcome)
    }
}

/// Builds the error of an action that is not a change.
fn not_a_change(action: Action) -> Error {
    debug_assert!(action.is_read());
    Error::new(
        ErrorCode::StageFailed,
        format!(
            "`recipe` with `action: {}` is not a change",
            action.as_str()
        ),
    )
}

/// The error of a `recipe` with `action: run` that stands inside a larger
/// program.
pub(crate) fn run_inside_program() -> Error {
    Error::new(
        ErrorCode::Unsupported,
        "`recipe` with `action: run` is the whole program of a call: it does not stand after or \
         before other stages and not inside `when`, `each` or `steps`; the program of the recipe \
         runs as if it had been given directly",
    )
    .with_stage(Stage::Bind)
    .with_problem("recipe_run_position")
    .with_fix("recipe run \"<name>\"")
}

/// Builds the target of the recipe file.
fn target(path: &Path, action: TargetAction, expect: Expect) -> Result<TargetSpec> {
    let path = AbsPath::new(path).map_err(|_| {
        Error::new(
            ErrorCode::StageFailed,
            format!(
                "the recipe file `{}` is not an absolute path",
                path.display()
            ),
        )
    })?;
    Ok(TargetSpec {
        path: TargetPath::Fs(path),
        action,
        expect,
        size_hint: None,
    })
}

/// Directories above `path` that do not exist, outermost first.
fn missing_dirs(path: &Path) -> Vec<PathBuf> {
    let mut missing: Vec<PathBuf> = path
        .ancestors()
        .skip(1)
        .take_while(|dir| !dir.exists())
        .map(Path::to_path_buf)
        .collect();
    missing.reverse();
    missing
}

/// The error of a save of a recipe that exists in the file of the scope, with the call that overwrites it.
fn recipe_exists_error(name: &str, scope: &str, path: &Path) -> Error {
    Error::new(
        ErrorCode::Exists,
        format!(
            "there is already a recipe `{name}` in the {scope} file `{}`; give `mode: overwrite` to \
             replace it",
            path.display()
        ),
    )
    .with_found(name.to_owned())
    .with_problem("recipe_exists")
    .with_fix(format!(
        "recipe save \"{name}\" program: <program> scope: {scope} mode: overwrite"
    ))
}

/// Plans the save of a recipe: validates the name and the program, finds the file of the scope and adds or replaces the recipe in it.
///
/// # Errors
///
/// Returns an error when an argument is wrong, the program does not parse, the file cannot be read or the recipe exists and `mode: overwrite` is not given.
fn plan_save(args: &BoundArgs, ctx: &ExecCtx) -> Result<FileChange> {
    let name = name_of(args, Action::Save)?;
    let program = text_of(args, "program")?.ok_or_else(|| missing(Action::Save, "program"))?;
    let description = text_of(args, "description")?.filter(|text| !text.is_empty());
    check_content(&program, description.as_deref())?;
    let scope = scope_of(args)?.unwrap_or(Scope::Project);
    let overwrite = text_of(args, "mode")?.as_deref() == Some("overwrite");
    validate_program(ctx, &name, &program)?;
    let places = locations(ctx)?;
    let path = places.file_for_write(scope)?;
    let mut file = store::load(&path)?.unwrap_or_default();
    let before = file.recipes.get(&name).map(|recipe| recipe.program.clone());
    if before.is_some() && !overwrite {
        return Err(recipe_exists_error(&name, scope.as_str(), &path));
    }
    file.recipes.insert(
        name.clone(),
        Recipe {
            name: name.clone(),
            description,
            program,
        },
    );
    let existed = path.is_file();
    let effect = Effect {
        status: EffectStatus::Ok,
        kind: COMMAND.to_owned(),
        targets: Some(1),
        target: Some(format!("recipe:{name}")),
        action: Some(if before.is_some() { "replace" } else { "save" }.to_owned()),
        before: before.map(Value::Text),
        after: Some(Value::Map(
            [
                ("scope".to_owned(), Value::Text(scope.as_str().to_owned())),
                ("file".to_owned(), Value::Text(path.display().to_string())),
            ]
            .into_iter()
            .collect(),
        )),
        ..Effect::default()
    };
    Ok(FileChange {
        dirs: if existed {
            Vec::new()
        } else {
            missing_dirs(&path)
        },
        content: Some(store::render(&file).into_bytes()),
        existed,
        effect,
        path,
    })
}

/// Plans the removal of the recipe.
fn plan_remove(args: &BoundArgs, ctx: &ExecCtx) -> Result<FileChange> {
    let name = name_of(args, Action::Remove)?;
    let places = locations(ctx)?;
    let found = places.find(&name, scope_of(args)?)?;
    let mut file: RecipeFile = store::load(&found.file)?.unwrap_or_default();
    file.recipes.remove(&name);
    let content = (!file.recipes.is_empty()).then(|| store::render(&file).into_bytes());
    let effect = Effect {
        status: EffectStatus::Ok,
        kind: COMMAND.to_owned(),
        targets: Some(1),
        target: Some(format!("recipe:{name}")),
        action: Some("remove".to_owned()),
        before: Some(Value::Text(found.recipe.program.clone())),
        after: Some(Value::Map(
            [
                (
                    "scope".to_owned(),
                    Value::Text(found.scope.as_str().to_owned()),
                ),
                (
                    "file".to_owned(),
                    Value::Text(found.file.display().to_string()),
                ),
            ]
            .into_iter()
            .collect(),
        )),
        ..Effect::default()
    };
    Ok(FileChange {
        path: found.file,
        dirs: Vec::new(),
        content,
        existed: true,
        effect,
    })
}

/// Configuration of the context with the call parameter `base` as `scope.base`,
/// as the engine binds the program of a call, so that a relative path of a
/// recipe that is saved resolves against the base of the call.
fn config_with_call_base(ctx: &ExecCtx) -> Cow<'_, Config> {
    let config = ctx.config();
    match ctx.options().base.as_deref() {
        Some(base) if config.scope.base.as_deref() != Some(base) => {
            let mut copy = config.clone();
            copy.scope.base = Some(base.to_owned());
            Cow::Owned(copy)
        }
        _ => Cow::Borrowed(config),
    }
}

/// Compiles the program of a recipe that is about to be saved, so that a
/// recipe that does not parse or bind is refused at once and not at its first
/// run. The program is bound with the base of the call, so a relative path is
/// accepted when the call gives `base`. A context without a front end skips
/// the check.
fn validate_program(ctx: &ExecCtx, name: &str, program: &str) -> Result<()> {
    let Some(frontend) = ctx.extensions().get::<dyn Frontend>() else {
        return Ok(());
    };
    frontend
        .compile(program, None, &config_with_call_base(ctx))
        .map(|_| ())
        .map_err(|mut error| {
            error.message = format!(
                "the program of recipe `{name}` is not valid: {}",
                error.message
            );
            error.with_detail("recipe", serde_json::Value::String(name.to_owned()))
        })
}

#[cfg(test)]
mod tests {
    use nurt_contracts::stage::{ArgValue, StageData};
    use nurt_testkit::ctx::TestContext;

    use super::*;

    /// Covers the case: actions are parsed by name.
    #[test]
    fn actions_are_parsed_by_name() {
        for action in [
            Action::Save,
            Action::List,
            Action::Show,
            Action::Run,
            Action::Remove,
        ] {
            assert_eq!(Action::parse(action.as_str()), Some(action));
        }
        assert_eq!(Action::parse("delete"), None);
        assert!(Action::List.is_read() && Action::Show.is_read());
        assert!(!Action::Save.is_read());
    }

    /// Covers the case: missing directories are listed outermost first.
    #[test]
    fn missing_directories_are_listed_outermost_first() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a/b/recipes.toml");
        let missing = missing_dirs(&file);
        assert_eq!(missing, vec![dir.path().join("a"), dir.path().join("a/b")]);
        assert!(missing_dirs(&dir.path().join("recipes.toml")).is_empty());
    }

    /// Covers the case: a run inside a program is refused with the repair.
    #[test]
    fn a_run_inside_a_program_is_refused_with_the_repair() {
        let error = run_inside_program();
        assert_eq!(error.code(), ErrorCode::Unsupported);
        assert!(error.message.contains("whole program"));
    }

    /// Creates the recipe with the program for the tests.
    fn recipe_of(name: &str, program: &str) -> Recipe {
        Recipe {
            name: name.to_owned(),
            description: Some(format!("Recipe {name}.")),
            program: program.to_owned(),
        }
    }

    /// Writes the recipes to the file for the tests.
    fn write_file(path: &Path, recipes: Vec<Recipe>) {
        let file = RecipeFile {
            recipes: recipes
                .into_iter()
                .map(|recipe| (recipe.name.clone(), recipe))
                .collect(),
        };
        std::fs::write(path, store::render(&file)).unwrap();
    }

    /// Creates the context with the places for the tests.
    fn context(places: Locations) -> ExecCtx {
        let mut extensions = nurt_contracts::stage::Extensions::new();
        extensions.insert(Arc::new(places));
        TestContext::new().builder().extensions(extensions).build()
    }

    /// Creates the arguments of the call for the tests.
    fn call(action: &str, fields: &[(&str, &str)]) -> BoundArgs {
        let mut args = BoundArgs::new(COMMAND).with(
            "action",
            ArgValue::Value(Value::Enum(action.to_owned())),
            false,
        );
        for (name, value) in fields {
            let value = match *name {
                "scope" | "mode" => Value::Enum((*value).to_owned()),
                _ => Value::Text((*value).to_owned()),
            };
            args.insert(*name, ArgValue::Value(value), false);
        }
        args
    }

    /// Returns the rows of the output for the tests.
    fn rows(output: StageOutput<'_>) -> Vec<Record> {
        match output.data {
            StageData::Records(stream) => stream.collect_bounded(100).unwrap(),
            _ => panic!("records are expected"),
        }
    }

    /// Creates the locations of the project for the tests.
    fn project(dir: &Path) -> Locations {
        Locations {
            account_dir: None,
            base: Some(dir.to_path_buf()),
            config_dir: None,
        }
    }

    /// Covers the case: list and show read the files of the project.
    #[test]
    fn list_and_show_read_the_files_of_the_project() {
        let dir = tempfile::tempdir().unwrap();
        write_file(
            &dir.path().join(store::PROJECT_FILE),
            vec![
                recipe_of("b-count", "find \"/srv\" |> count"),
                recipe_of("a-find", "find \"/srv\""),
            ],
        );
        let ctx = context(project(dir.path()));
        let listed = rows(
            RecipeCommand
                .execute(&call("list", &[]), StageInput::none(), &ctx)
                .unwrap(),
        );
        let names: Vec<_> = listed
            .iter()
            .map(|record| {
                record
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap()
                    .to_owned()
            })
            .collect();
        assert_eq!(names, ["a-find", "b-count"]);
        assert_eq!(
            listed[1].get("first_line").and_then(Value::as_str),
            Some("find \"/srv\" |> count")
        );
        assert_eq!(listed[1].get("shadowed"), Some(&Value::Bool(false)));
        let shown = rows(
            RecipeCommand
                .execute(
                    &call("show", &[("name", "a-find")]),
                    StageInput::none(),
                    &ctx,
                )
                .unwrap(),
        );
        assert_eq!(
            shown[0].get("program").and_then(Value::as_str),
            Some("find \"/srv\"")
        );
        assert_eq!(
            shown[0].get("scope").and_then(Value::as_str),
            Some("project")
        );
        let missing = RecipeCommand
            .execute(
                &call("show", &[("name", "nothing")]),
                StageInput::none(),
                &ctx,
            )
            .err()
            .unwrap();
        assert_eq!(missing.code(), ErrorCode::NotFound);
    }

    /// Covers the case: save plans a new file and refuses to replace without overwrite.
    #[test]
    fn save_plans_a_new_file_and_refuses_to_replace_without_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context(project(dir.path()));
        let save = call(
            "save",
            &[("name", "count-all"), ("program", "find \"/srv\" |> count")],
        );
        let plan = RecipeCommand.plan(&save, StageInput::none(), &ctx).unwrap();
        assert_eq!(plan.changes.len(), 1);
        let change = plan.state::<FileChange>().unwrap();
        assert!(!change.existed);
        assert!(change.path.ends_with(store::PROJECT_FILE));
        let text = String::from_utf8(change.content.clone().unwrap()).unwrap();
        assert!(text.contains("[recipe.count-all]"), "{text}");

        write_file(
            &dir.path().join(store::PROJECT_FILE),
            vec![recipe_of("count-all", "find \"/srv\"")],
        );
        let exists = RecipeCommand
            .plan(&save, StageInput::none(), &ctx)
            .err()
            .unwrap();
        assert_eq!(exists.code(), ErrorCode::Exists);
        assert!(exists.fix.iter().any(|fix| fix.contains("mode: overwrite")));
        let overwrite = call(
            "save",
            &[
                ("name", "count-all"),
                ("program", "find \"/srv\" |> count"),
                ("mode", "overwrite"),
            ],
        );
        let plan = RecipeCommand
            .plan(&overwrite, StageInput::none(), &ctx)
            .unwrap();
        let change = plan.state::<FileChange>().unwrap();
        assert!(change.existed);
        assert_eq!(change.effect.action.as_deref(), Some("replace"));
    }

    /// Covers the case: save refuses a bad name an empty program and a missing base.
    #[test]
    fn save_refuses_a_bad_name_an_empty_program_and_a_missing_base() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context(project(dir.path()));
        let bad = call("save", &[("name", "A/b"), ("program", "count")]);
        assert_eq!(
            RecipeCommand
                .plan(&bad, StageInput::none(), &ctx)
                .err()
                .unwrap()
                .code(),
            ErrorCode::InvalidValue
        );
        let empty = call("save", &[("name", "ok"), ("program", " ")]);
        assert_eq!(
            RecipeCommand
                .plan(&empty, StageInput::none(), &ctx)
                .err()
                .unwrap()
                .code(),
            ErrorCode::InvalidValue
        );
        let no_base = context(Locations::default());
        let fine = call("save", &[("name", "ok"), ("program", "count")]);
        assert_eq!(
            RecipeCommand
                .plan(&fine, StageInput::none(), &no_base)
                .err()
                .unwrap()
                .code(),
            ErrorCode::MissingParam
        );
    }

    /// Covers the case: remove deletes the file with its last recipe.
    #[test]
    fn remove_deletes_the_file_with_its_last_recipe() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(store::PROJECT_FILE);
        write_file(
            &file,
            vec![recipe_of("one", "count"), recipe_of("two", "count")],
        );
        let ctx = context(project(dir.path()));
        let first = RecipeCommand
            .plan(
                &call("remove", &[("name", "one")]),
                StageInput::none(),
                &ctx,
            )
            .unwrap();
        let change = first.state::<FileChange>().unwrap();
        let text = String::from_utf8(change.content.clone().unwrap()).unwrap();
        assert!(text.contains("[recipe.two]") && !text.contains("[recipe.one]"));

        write_file(&file, vec![recipe_of("two", "count")]);
        let last = RecipeCommand
            .plan(
                &call("remove", &[("name", "two")]),
                StageInput::none(),
                &ctx,
            )
            .unwrap();
        assert!(last.state::<FileChange>().unwrap().content.is_none());
        let missing = RecipeCommand
            .plan(
                &call("remove", &[("name", "gone")]),
                StageInput::none(),
                &ctx,
            )
            .err()
            .unwrap();
        assert_eq!(missing.code(), ErrorCode::NotFound);
    }

    /// Covers the case: run that reaches the stage is refused.
    #[test]
    fn run_that_reaches_the_stage_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context(project(dir.path()));
        let error = RecipeCommand
            .plan(&call("run", &[("name", "x")]), StageInput::none(), &ctx)
            .err()
            .unwrap();
        assert_eq!(error.code(), ErrorCode::Unsupported);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
