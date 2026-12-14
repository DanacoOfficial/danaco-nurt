<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/architecture/library-modules.md -->
<!-- Responsibility:   Evaluates whether libnurt should load the groups git, language and JavaScript as modules on demand, after the cargo features and the library profile. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Modules of `libnurt` loaded on demand: evaluation

Item 8.6 of the list of release 0.1.10 proposes three modules, `libnurt-lang`, `libnurt-git` and `libnurt-js`, that the library loads when a call needs them and that it checks by the SHA-256 sum and the ABI version before use. The item asks for an evaluation after the cargo features of item 8.3 and the profile of item 8.5. This document is that evaluation. The result is a recommendation; no module is implemented in 0.1.10.

## What exists after items 8.3 and 8.5

- The crate `nurt-core` has the features `language`, `code`, `directory`, `documents`, `extensions`, `git`, `log`, `network`, `remote`, `schedule` and `verify`; the default feature `full` holds all of them. `nurt-ffi` forwards the same features, and a variant of the library is built with `cargo build --profile library -p nurt-ffi --no-default-features --features <list>`.
- The release builds the library with the profile `library` (`opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `strip = "symbols"`). The executable keeps the profile `release`.
- The size of the library with the new profile and of each variant is not measured yet: it needs the build of the whole library, which belongs to the cycle that measures the size (`tools/release/crate_sizes.py`, item 8.10, needs `cargo-bloat`). The baseline of release 0.1.9 stays the reference: `libnurt.so.1` 117.7 MiB (`.text` 70 MB, `.rodata` 38 MB), `libnurt.a` of a musl target 304.5 MiB, 653 packages in the tree of `nurt-ffi`.

## Where the weight is

`cargo tree -p nurt-ffi -e normal -i <package>` shows which crates of the workspace pull the large dependencies into the library:

| Dependency | Pulled by | Group |
|---|---|---|
| `wasmtime` | `nurt-ext` (through `nurt-core`) | `extensions` |
| `gix`, `russh` | `nurt-git`, `nurt-git-ops`, `nurt-git-transport` | `git` |
| `ldap3` | `nurt-directory` | `directory` |
| `rustls`, `ureq` | `nurt-net`, `nurt-remote`, `nurt-directory`, the Git crates | `network`, `remote`, `directory`, `git` |
| `tree-sitter` | `nurt-code`, `nurt-net` | `code`, `network` |
| `rquickjs` (JavaScript) | not in the tree of `nurt-ffi` | none |

The groups that carry the weight are therefore `extensions`, `git`, `directory`, `network` and `remote`; each is a feature now.

## The three proposed modules

### `libnurt-git`

The group `git` is the largest candidate after `extensions`: `gix`, `russh` and the transport crate. Its boundary is clean at the level of the crates (the feature `git` gates the registration of the stages and the repository queries of the process services). A dynamic module, however, needs a boundary that is stable between two builds:

- The stages of the group are Rust trait objects (`StageImpl`, `StageRegistrar`) that take the execution context (`ExecCtx`), the services, the log of the operations and the cancel token. Rust has no stable ABI for them, so a module compiled apart from the library cannot hand them over; the module must be built in the same cycle with the same compiler, or the boundary must be rewritten as a C interface that carries records, the context, the log transactions, the events and the cancellation.
- The existing native extension interface (`nurt_ext_api`, `nurt_ext_run`, `nurt_ext_free`, JSON requests and responses, feature `native` of `nurt-ext`) is a C boundary with an API version, but it does not give the commands the services of the engine, and a native command cannot write files; the commands of `nurt-git-ops` (`switch`, `restore`, `reset`, `merge`, `rebase`, `stash`, `pull`, `push`) change the working tree through the log of the operations. They cannot run through it.
- The interface would need a hash check in addition to the version check; neither exists for native extensions today.

### `libnurt-lang`

The language front end is needed by every call that takes a program (`nurt_parse`, `nurt_check`, a run). Since item 8.1 it is part of the engine of the library, and its own code is small: the dependency that the feature `language` removes is `nurt-bind`; `nurt-syntax`, `nurt-correct` and `nurt-help` stay because the engine uses them without the front end. A module for it would be loaded by nearly every host that loads the library, so it would save no size and would add a failure mode (a missing or mismatched module breaks `parse`). It is not a candidate.

### `libnurt-js`

The JavaScript engine (`nurt-js`, `rquickjs`) and the compatibility interpreters are linked into the executable (`nurt-cli`, features `sh`, `cmd`, `pwsh`, `node`), not into the library: `rquickjs` is not in the tree of `nurt-ffi`. A module `libnurt-js` would add a capability to the library instead of taking weight from it. That is a feature request, not a size measure, and it is outside item 8.

## The target that weighs most cannot load modules

The library of the musl targets is the static archive `libnurt.a` (304.5 MiB, the largest figure of the baseline). A static archive is linked into the program of the host; there is nothing to load at run time. Modules would help only the shared libraries (`libnurt.so.1`, `nurt.dll`, `libnurt.1.dylib`), whose baseline is 117.7 MiB, and the musl archive would need the variants of item 8.3 in any case.

## Recommendation

1. Do not implement modules loaded on demand in 0.1.10. The variants of item 8.3 give the same saving for a host that does not need a group, without a second artifact, a hash check, a load path per platform or a new failure mode, and they work on the musl targets as well.
2. Measure first (item 8.10): the profile `library` against the baseline, then a variant without `git`, one without `extensions` and one without both, with `size_budget.py archives` and `crate_sizes.py`. The numbers decide whether a variant is worth a published archive.
3. Decide with Danaco Official whether a release publishes a smaller variant of `nurt-lib` (the name of the archive and the groups it keeps are visible to integrators, so they need approval).
4. Reconsider a module for `git` only if the measurement shows that the group is a large share of the shared library and the variant archive is not acceptable. The design then starts from a C interface for the stages of the group and from a check of the version of the interface and of the SHA-256 sum of the module, as the item states.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
