// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::com
// Responsibility:   COM objects of Windows scripts emulated on Nurt commands: WScript.Shell, Scripting.FileSystemObject, Shell.Application.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! COM objects of Windows scripts, emulated on the commands of the Nurt
//! engine and the standard library.
//!
//! The crate forbids `unsafe` code, so the objects are not created through
//! `CoCreateInstance`; each supported class is a Rust implementation of the
//! members that scripts use:
//!
//! | ProgID | Module | What changes the system |
//! |---|---|---|
//! | `WScript.Shell` | `shell` | `run`, the registry commands (`read`, `write`, `remove` on `registry:` paths) |
//! | `Scripting.FileSystemObject` | `filesystem` | `write`, `copy`, `move`, `remove`, `create` |
//! | `Shell.Application` | `application` | `run`, `copy`, `archive.extract` |
//!
//! Reads of the file system (`FileExists`, `GetFolder`, `OpenTextFile` for
//! reading) use the standard library: they change nothing and need no entry
//! of the log. Every change goes through the
//! [`nurt_ps_runtime::SystemGateway`], so `nurt undo` reverts it and `-WhatIf`
//! of a calling script block does not apply to it (COM methods have no
//! `ShouldProcess`).
//!
//! Any other ProgID that looks like one gives a type whose creation fails
//! with `E_COM_UNSUPPORTED` and the ProgID in the message. Creation on a
//! system other than Windows fails with `E_PLATFORM`.

use std::any::Any;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use nurt_ps_runtime::{
    CallContext, MemberInfo, NetInstance, Platform, PsType, RuntimeError, TypeKind, TypeProvider,
    TypeRef, Value,
};

pub(crate) mod application;
pub(crate) mod collection;
pub(crate) mod filesystem;
pub(crate) mod paths;
pub(crate) mod shell;
pub(crate) mod stream;

/// Full name of the type of every COM object, as .NET reports it.
const COM_TYPE_NAME: &str = "System.__ComObject";

/// What a `CopyHere` or `MoveHere` of `Shell.Application` takes: a file
/// system path, a member of an archive, a whole archive or several of them.
#[derive(Clone, Debug)]
pub(crate) enum Source {
    /// A file or a directory.
    Path(PathBuf),
    /// A member of an archive.
    ZipMember {
        /// The archive file.
        archive: PathBuf,
        /// The member path with `/` separators.
        member: String,
        /// Whether the member is a directory.
        directory: bool,
    },
    /// Every member of an archive.
    ZipAll {
        /// The archive file.
        archive: PathBuf,
    },
    /// Several sources.
    Many(Vec<Source>),
}

/// The [`Source`] of a value that is a COM object with one.
pub(crate) fn source_of(value: &Value) -> Option<Source> {
    match value {
        Value::Instance(instance) => instance
            .as_any()
            .downcast_ref::<ComObject>()
            .and_then(|object| object.node.source()),
        _ => None,
    }
}

/// One COM object: the behaviour behind a [`ComObject`].
pub(crate) trait Node: fmt::Debug + Send + Sync {
    /// The ProgID or the name of the interface, for messages.
    fn class(&self) -> &'static str;

    /// Members for `Get-Member`.
    fn members(&self) -> Vec<MemberInfo> {
        Vec::new()
    }

    /// Value of the property `name`; `Ok(None)` when there is none.
    fn get(&self, name: &str, cx: &mut dyn CallContext) -> Result<Option<Value>, RuntimeError> {
        let _ = (name, cx);
        Ok(None)
    }

    /// Sets the property `name`; `Ok(false)` when there is none.
    fn set(
        &self,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let _ = (name, value, cx);
        Ok(false)
    }

    /// Calls the method `name`; `Ok(None)` when there is none.
    fn call(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError>;

    /// The elements when the object is a collection.
    fn items(&self, cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        let _ = cx;
        None
    }

    /// The element at `index` when the object has a default indexer.
    fn index(
        &self,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        let _ = (index, cx);
        Ok(None)
    }

    /// The files that the object stands for in `CopyHere`.
    fn source(&self) -> Option<Source> {
        None
    }

    /// `ToString()`.
    fn text(&self) -> String {
        COM_TYPE_NAME.to_owned()
    }

    /// Releases the object.
    fn dispose(&self) {}
}

/// The type of the objects: `System.__ComObject` with the members of the
/// emulated interface.
#[derive(Debug)]
struct ComObjectType {
    members: Vec<MemberInfo>,
}

impl PsType for ComObjectType {
    /// Returns the full name of the type.
    fn full_name(&self) -> &str {
        COM_TYPE_NAME
    }

    /// Returns the kind of the type.
    fn kind(&self) -> TypeKind {
        TypeKind::Class
    }

    /// Returns none because the type has no base type.
    fn base_type(&self) -> Option<TypeRef> {
        None
    }

    /// Returns the instance members of the type.
    fn instance_members(&self) -> Vec<MemberInfo> {
        self.members.clone()
    }
}

/// A COM object as the interpreter sees it.
#[derive(Debug)]
struct ComObject {
    node: Box<dyn Node>,
    ty: TypeRef,
}

/// Wraps a node into a value of the interpreter.
pub(crate) fn wrap(node: impl Node + 'static) -> Value {
    let ty: TypeRef = Arc::new(ComObjectType {
        members: node.members(),
    });
    Value::Instance(Arc::new(ComObject {
        node: Box::new(node),
        ty,
    }))
}

impl NetInstance for ComObject {
    /// Returns the type of the object.
    fn ps_type(&self) -> TypeRef {
        self.ty.clone()
    }

    /// Returns the object as a dynamic value.
    fn as_any(&self) -> &dyn Any {
        self
    }

    /// Returns the value of the property.
    fn get_property(
        &self,
        name: &str,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        self.node.get(name, cx)
    }

    /// Sets the value of the property.
    fn set_property(
        &self,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        self.node.set(name, value, cx)
    }

    /// Invokes the method of the object.
    fn invoke_method(
        &self,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        match self.node.call(name, args, cx)? {
            Some(value) => Ok(Some(value)),
            None if args.is_empty() => self.node.get(name, cx),
            None => Ok(None),
        }
    }

    /// Returns the members of the object.
    fn members(&self) -> Vec<MemberInfo> {
        self.node.members()
    }

    /// Returns the items of the object for enumeration.
    fn enumerate(&self, cx: &mut dyn CallContext) -> Option<Vec<Value>> {
        self.node.items(cx)
    }

    /// Returns the item at the index.
    fn index_get(
        &self,
        index: &Value,
        cx: &mut dyn CallContext,
    ) -> Result<Option<Value>, RuntimeError> {
        self.node.index(index, cx)
    }

    /// Returns the text form of the object.
    fn to_text(&self, cx: &mut dyn CallContext) -> String {
        let _ = cx;
        self.node.text()
    }

    /// Releases the resources of the object.
    fn dispose(&self) {
        self.node.dispose();
    }
}

/// A COM class: creates the object of one ProgID.
#[derive(Debug)]
struct ComClass {
    prog_id: String,
    factory: Option<fn() -> Value>,
}

impl PsType for ComClass {
    /// Returns the full name of the type.
    fn full_name(&self) -> &str {
        COM_TYPE_NAME
    }

    /// Returns the kind of the type.
    fn kind(&self) -> TypeKind {
        TypeKind::Class
    }

    /// Returns none because the type has no base type.
    fn base_type(&self) -> Option<TypeRef> {
        None
    }

    /// Creates the COM object of the requested program identifier.
    fn construct(&self, args: &[Value], cx: &mut dyn CallContext) -> Result<Value, RuntimeError> {
        let _ = args;
        if cx.platform() != Platform::Windows {
            return Err(RuntimeError::platform(
                &format!("COM class '{}'", self.prog_id),
                Platform::Windows.name(),
            ));
        }
        match self.factory {
            Some(factory) => Ok(factory()),
            None => Err(paths::unsupported_prog_id(&self.prog_id)),
        }
    }
}

/// Returns the shell scripting object.
fn shell_object() -> Value {
    wrap(shell::WshShell)
}

/// Returns the file system object.
fn file_system_object() -> Value {
    wrap(filesystem::FileSystemObject)
}

/// Returns the shell application object.
fn shell_application() -> Value {
    wrap(application::ShellApplication)
}

/// The factory of a supported ProgID, with or without the version suffix.
fn factory_of(prog_id: &str) -> Option<fn() -> Value> {
    let lower = prog_id.to_ascii_lowercase();
    let name = lower.strip_suffix(".1").unwrap_or(&lower);
    match name {
        "wscript.shell" => Some(shell_object),
        "scripting.filesystemobject" => Some(file_system_object),
        "shell.application" => Some(shell_application),
        _ => None,
    }
}

/// Whether the text has the form of a ProgID: parts of letters, digits and
/// underscores separated by dots.
fn looks_like_prog_id(text: &str) -> bool {
    text.contains('.')
        && !text.starts_with('.')
        && !text.ends_with('.')
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '_'))
}

/// The provider of the COM classes.
struct ComProvider;

impl TypeProvider for ComProvider {
    /// Returns the name of the type resolver.
    fn name(&self) -> &str {
        "nurt-ps-cmdlets-com"
    }

    /// Resolves the type with the full name.
    fn resolve(&self, full_name: &str, arguments: &[TypeRef]) -> Option<TypeRef> {
        let _ = (full_name, arguments);
        None
    }

    /// Returns the names of the types of the resolver.
    fn type_names(&self) -> Vec<String> {
        Vec::new()
    }

    /// Resolves the type of the program identifier.
    fn resolve_prog_id(&self, prog_id: &str) -> Option<TypeRef> {
        let factory = factory_of(prog_id);
        if factory.is_none() && !looks_like_prog_id(prog_id) {
            return None;
        }
        Some(Arc::new(ComClass {
            prog_id: prog_id.to_owned(),
            factory,
        }))
    }
}

/// The provider of the emulated COM classes, to be added to the type
/// registry of a session.
#[must_use]
pub fn provider() -> Arc<dyn TypeProvider> {
    Arc::new(ComProvider)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
