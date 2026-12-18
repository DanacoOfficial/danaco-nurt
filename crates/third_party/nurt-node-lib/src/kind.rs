// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-lib/src/kind.rs
// Responsibility:   Kinds of built-in sources and the parameters of the function that wraps each kind.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Kinds of built-in sources and the parameters of the function that wraps
//! each kind.
//!
//! The file is shared by the library and by `build.rs`, so that the build
//! script and the loader wrap a source in the same function. It names no other
//! item of the crate.

/// Kind of a built-in source, the same classification that
/// `GetBuiltinSourceType` of Node applies to the id of a file of `lib/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuiltinKind {
    /// `internal/bootstrap/realm`: the loader of the internal modules.
    BootstrapRealm,
    /// The other files of `internal/bootstrap/`.
    Bootstrap,
    /// The files of `internal/per_context/`: `primordials`, `domexception`,
    /// `messageport`.
    PerContext,
    /// The files of `internal/main/`: the entry points that the host runs.
    Main,
    /// Every other file: a module that `require` of the internal loader loads.
    Function,
}

impl BuiltinKind {
    /// Kind of the file with the given id.
    pub fn from_id(id: &str) -> BuiltinKind {
        if id.starts_with("internal/bootstrap/realm") {
            BuiltinKind::BootstrapRealm
        } else if id.starts_with("internal/bootstrap/") {
            BuiltinKind::Bootstrap
        } else if id.starts_with("internal/per_context/") {
            BuiltinKind::PerContext
        } else if id.starts_with("internal/main/") {
            BuiltinKind::Main
        } else {
            BuiltinKind::Function
        }
    }

    /// Names of the parameters of the function that wraps the source, in the
    /// order in which the loader passes the arguments.
    pub const fn parameters(self) -> &'static [&'static str] {
        match self {
            BuiltinKind::BootstrapRealm => &[
                "process",
                "getLinkedBinding",
                "getInternalBinding",
                "primordials",
            ],
            BuiltinKind::Bootstrap | BuiltinKind::Main => {
                &["process", "require", "internalBinding", "primordials"]
            }
            BuiltinKind::PerContext => &[
                "exports",
                "primordials",
                "privateSymbols",
                "perIsolateSymbols",
            ],
            BuiltinKind::Function => &[
                "exports",
                "require",
                "module",
                "process",
                "internalBinding",
                "primordials",
            ],
        }
    }

    /// Text of a script whose completion value is the function that wraps
    /// `body`: the body starts on the line of the parameter list, so that
    /// the line numbers of the stack traces are the ones of the file.
    pub fn wrap(self, body: &str) -> String {
        format!(
            "(function ({}) {{{}\n}})",
            self.parameters().join(", "),
            body
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
