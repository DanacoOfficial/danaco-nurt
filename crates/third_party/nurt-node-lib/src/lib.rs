// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-lib
// Responsibility:   The JavaScript library of Node.js, embedded as bytecode or text, and the registry of built-in modules.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The JavaScript library of Node.js for the Node layer of Danaco Nurt.
//!
//! The directory `lib/` of the crate is the directory `lib/` of the
//! `nodejs/node` repository at the version in the file `NODE_VERSION`
//! (MIT license, see `NOTICE`), without changes. `build.rs` compiles every
//! file to bytecode of the engine behind `nurt-js` and embeds the bytecode; the
//! feature `source` embeds the text instead.
//!
//! The crate holds no engine and runs no code. It answers three questions:
//!
//! * which modules exist ([`find`], [`builtin_ids`], [`builtins`]) and what each
//!   one is ([`Builtin::kind`], [`BuiltinKind::parameters`]);
//! * which of them user code may require ([`can_be_required_by_users`],
//!   [`can_be_required_without_scheme`], [`normalize_requirable_id`],
//!   [`builtin_modules`], the list of `require('module').builtinModules`);
//! * which version of Node the library follows ([`node_version`],
//!   [`version_tag`]) and which engine format the bytecode has
//!   ([`bytecode_version`]).
//!
//! The loader that gives a module to the engine is the binding `builtins` of
//! `nurt-node-bindings`; the sequence that runs the bootstrap scripts is the
//! module `bootstrap` of `nurt-nodehost`.

#![deny(missing_docs)]

mod kind;
mod policy;
mod table;

pub use kind::BuiltinKind;
pub use policy::{BuiltinPolicy, POLICIES, policy};
pub use table::{
    Builtin, Payload, builtin_count, builtin_ids, builtin_modules, builtins, bytecode_version,
    can_be_required_by_users, can_be_required_without_scheme, exists, find, has_bytecode,
    is_builtin, node_version, normalize_requirable_id, scheme_only_ids, version_tag,
};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
