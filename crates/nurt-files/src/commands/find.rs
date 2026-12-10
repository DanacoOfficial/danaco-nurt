// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::commands::find
// Responsibility:   `find`: entries below a directory, selected by name pattern and attributes.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `find`: entries below a directory, selected by name pattern and
//! attributes.
//!
//! The walk, the records and the orders are those of the listing in
//! [`super::list`]. `find` adds name patterns (`glob`, `case_sensitive`),
//! exclusions (`exclude`, `exclude_preset`, `gitignore`), links
//! (`follow_links`), file types (`file_type`, the table of
//! [`super::file_types`] shared with `search`) and fuzzy ranking (`fuzzy`).
//! `path` is one directory or a list of directories. The directories are
//! searched in the order given; the records of one directory follow those of
//! the directory before it, in the order of `sort`, and an entry that
//! several directories reach is reported once, at its first occurrence.
//!
//! A root that is a directory is not a result, whatever `type` says. The
//! one exception is `depth: 0`, which asks for the root alone: `find "/a"
//! depth: 0 type: any` yields exactly one record for an existing path and
//! fails with `E_NOT_FOUND` otherwise. A root that is a file has no contents
//! and is a candidate like any entry.

use std::collections::HashSet;
use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, InputKinds, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::Value;

use super::file_types::TypeFilter;
use super::list::{
    Listing, PATH, Root, SORT, Selection, SortKey, SortSpec, View, actual_root, choice,
    depth_param, descending, kind_param, root_list_param, static_info, type_error,
};
use crate::common::params::{WalkFilters, walk_filters};
use crate::common::path::PATH_FIELD;
use crate::fuzzy::FuzzyQuery;
use crate::registry;
use crate::walk::{KindFilter, WalkOptions, compile_globs};

const COMMAND: &str = "find";
const GLOB: &str = "glob";
const FOLLOW_LINKS: &str = "follow_links";
const FILE_TYPE: &str = "file_type";
const FUZZY: &str = "fuzzy";
const CASE_SENSITIVE: &str = "case_sensitive";
const VCS: &str = "vcs";

const SORT_VALUES: [&str; 4] = ["path", "modified", "size", "rank"];

/// Glob that matches every path; a list containing it selects every entry.
const MATCH_ALL: &str = "**";

/// Shallowest depth of `find`: the root itself, which `depth: 0` asks for.
const MIN_DEPTH: u32 = 0;

/// Implementation of `find`.
pub(crate) struct Find;

impl StageImpl for Find {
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
        FindParams::read(args)?.listing_parts()?;
        Ok(static_info(args))
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Find {
    /// Runs the stage and returns its output.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let params = FindParams::read(args)?;
        if let Some(texts) = registry::path_texts(args, PATH)? {
            let selection = registry::Walk {
                depth: params.depth,
                kind: params.kind,
                globs: params.globs,
                root: true,
                keys_first: false,
            };
            return registry::listing(ctx, &texts, &selection);
        }
        params.run_roots(ctx, root_list_param(args, ctx)?)
    }
}

/// Stages of this module.
pub(crate) fn stages() -> Vec<Arc<dyn StageImpl>> {
    vec![Arc::new(Find)]
}

/// Parameters of `find`.
struct FindParams {
    globs: Vec<String>,
    kind: KindFilter,
    depth: Option<u32>,
    follow_links: bool,
    vcs: bool,
    filters: WalkFilters,
    types: Option<TypeFilter>,
    fuzzy: Option<String>,
    case_sensitive: bool,
    sort: SortSpec,
    view: View,
}

impl FindParams {
    /// Reads the settings of the search from the arguments.
    fn read(args: &BoundArgs) -> Result<Self> {
        let fuzzy = match args.value(FUZZY) {
            None | Some(Value::Null) => None,
            Some(Value::Text(text)) => Some(text.clone()),
            Some(_) => return Err(type_error(args.command(), FUZZY, "a text")),
        };
        let key = match choice(args, SORT, &SORT_VALUES)? {
            Some("modified") => SortKey::Modified,
            Some("size") => SortKey::Size,
            Some("rank") if fuzzy.is_none() => {
                return Err(Error::new(
                    ErrorCode::MissingParam,
                    "`sort: rank` needs `fuzzy`: give the text to rank the names by",
                ));
            }
            Some("rank") => SortKey::Rank,
            _ => SortKey::Path,
        };
        let mut globs = text_list(args, GLOB, "a glob or a list of globs")?;
        if args.value(GLOB).is_none() || globs.iter().any(|glob| glob == MATCH_ALL) {
            globs.clear();
        }
        Ok(Self {
            globs,
            kind: kind_param(args, KindFilter::File)?,
            depth: depth_param(args, MIN_DEPTH)?,
            follow_links: args.bool(FOLLOW_LINKS)?.unwrap_or(false),
            vcs: args.bool(VCS)?.unwrap_or(false),
            filters: walk_filters(args)?,
            types: file_types(args)?,
            fuzzy,
            case_sensitive: args.bool(CASE_SENSITIVE)?.unwrap_or(true),
            sort: SortSpec {
                key,
                descending: descending(args)?,
            },
            view: View::read(args)?,
        })
    }

    /// Settings of the walker and the selection.
    ///
    /// # Errors
    ///
    /// Fails with `E_INVALID_VALUE` for a glob that is not valid.
    fn listing_parts(&self) -> Result<(WalkOptions, Selection)> {
        let mut options = WalkOptions {
            min_depth: MIN_DEPTH,
            max_depth: self.depth,
            kind: self.kind,
            follow_links: self.follow_links,
            globs: self.globs.clone(),
            case_sensitive: self.case_sensitive,
            ..WalkOptions::default()
        };
        self.filters.apply(&mut options);
        // The sizes view walks every entry to total it; the selection then
        // leaves the contents of version control directories out.
        options.skip_vcs_contents = !self.vcs && self.view != View::Sizes;
        let globs = if self.view == View::Sizes {
            compile_globs(&self.globs, self.case_sensitive)?
        } else {
            None
        };
        let fuzzy = self.fuzzy.as_deref().map(|query| {
            let case_sensitive = query.chars().any(char::is_uppercase);
            FuzzyQuery::new(query, case_sensitive)
        });
        let selection = Selection {
            min_depth: MIN_DEPTH,
            max_depth: self.depth,
            kind: self.kind,
            globs,
            names: self.types.clone(),
            fuzzy,
            skip_directory_root: self.depth != Some(0),
            skip_vcs_contents: !self.vcs,
        };
        Ok((options, selection))
    }

    /// Returns the listing of the root with the options and the selection.
    fn listing(&self, root: Root, options: WalkOptions, selection: Selection) -> Listing {
        Listing {
            root,
            options,
            view: self.view,
            selection,
            sort: self.sort,
        }
    }

    /// Searches `roots` in order and returns the records of every directory
    /// one after the other, each entry once.
    ///
    /// # Errors
    ///
    /// As [`Listing::run`], for the first directory that fails.
    fn run_roots<'a>(&self, ctx: &'a ExecCtx, roots: Vec<AbsPath>) -> Result<StageOutput<'a>> {
        let fs = ctx.require_fs()?;
        if let [only] = roots.as_slice() {
            let (options, selection) = self.listing_parts()?;
            let root = actual_root(ctx, fs, only.clone());
            return self.listing(root, options, selection).run(ctx);
        }
        let mut records = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut render = None;
        for path in roots {
            let (options, selection) = self.listing_parts()?;
            let root = actual_root(ctx, fs, path);
            let output = self.listing(root, options, selection).run(ctx)?;
            render = output.render;
            for item in StageInput::from(output).into_records()? {
                let record = item?;
                let first = match record.get(PATH_FIELD) {
                    Some(Value::Path(text) | Value::Text(text)) => seen.insert(text.clone()),
                    _ => true,
                };
                if first {
                    records.push(record);
                }
            }
        }
        let output = StageOutput::records(RecordStream::from_records(records));
        Ok(match render {
            Some(hint) => output.with_render(hint),
            None => output,
        })
    }
}

/// Patterns of a `glob | list<glob>` or `list<text>` parameter.
fn text_list(args: &BoundArgs, name: &str, expected: &str) -> Result<Vec<String>> {
    let item = |value: &Value| match value {
        Value::Glob(text) | Value::Text(text) | Value::Enum(text) => Ok(text.clone()),
        _ => Err(type_error(args.command(), name, expected)),
    };
    match args.value(name) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::List(items)) => items.iter().map(item).collect(),
        Some(value) => item(value).map(|text| vec![text]),
    }
}

/// Files selected by `file_type`; `None` for an empty list.
///
/// # Errors
///
/// Fails with `E_TYPE` for a value that is not a text or a list of texts and
/// with `E_UNKNOWN_VALUE` for a name of no known type.
fn file_types(args: &BoundArgs) -> Result<Option<TypeFilter>> {
    let wanted = text_list(args, FILE_TYPE, "a list of file types")?;
    if wanted.is_empty() {
        return Ok(None);
    }
    TypeFilter::new(&wanted, &[], FILE_TYPE, FILE_TYPE).map(Some)
}

#[cfg(test)]
#[path = "tests/find.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
