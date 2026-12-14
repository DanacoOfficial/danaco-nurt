<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tools/release/duplicate-packages.md -->
<!-- Responsibility:   Lists the packages of Cargo.lock that exist in several versions, the dependents that keep the older versions, and the changes that remove a duplicate. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Packages in several versions

Item 8.7 of the list of release 0.1.10 asks for fewer packages in several versions in `Cargo.lock` and for dependency features that no code uses. `Cargo.lock` held 64 such packages at the start of the release (999 packages in all). This page records what the release changed, which duplicates remain and who keeps them.

The lists below come from `cargo metadata --offline --format-version 1` of the tree of 0.1.10. They count every kind of dependency and every target, as `Cargo.lock` does, so a package that only a test, a build script or another operating system needs is listed as well. The build of the library on Linux holds fewer duplicates than the lock.

## Changed in 0.1.10

| Change | Effect |
|---|---|
| `crates/third_party/jaq-json` uses `foldhash` 0.2 instead of 0.1 (`serde_json` and `hashbrown` already use 0.2) | `foldhash` 0.1.5 leaves the lock; the hashes of numbers that the crate computes are not visible outside it and its tests pass |
| `sysinfo` is built with the features `disk` and `system` only (the code reads the host name, the kernel version, the uptime, the processes and the disks) | the features `component`, `gpu`, `network` and `user` and, on macOS, the package `objc2-open-directory` leave the lock |

After the change `Cargo.lock` holds 997 packages and 63 of them exist in several versions.

## Remaining duplicates

The column lists the dependents of the older versions (the first six). External crates keep the older version of every package below. The workspace keeps an older version itself in two cases: `num-bigint` 0.4.8 (the swc crates and `der-parser` need 0.4, so moving the workspace to 0.5 used by `russh` removes nothing) and `parking_lot` 0.12.5 (`crossterm`, `hickory-resolver`, `moka`, `prodash` and `referencing` need 0.12, so moving to 0.13 used by `gix` removes nothing). A duplicate leaves the lock when the dependent moves to the newer version, which needs a release of that crate and the update of the lock with network access (`cargo update -p <crate>`); the build server of this release has no access to the registry, so no such update was made.

| Package | Versions | Dependents of the older versions |
|---|---|---|
| `base64` | 0.22.1, 0.23.1 | `jaq-std`, `sunlight`, `swc_ecma_transforms_react`, `wasmtime-internal-cache` |
| `bit-set` | 0.8.0, 0.11.1 | `fancy-regex` |
| `bit-vec` | 0.8.0, 0.9.1, 0.10.2 | `bit-set`, `yasna` |
| `bitflags` | 1.3.2, 2.13.2 | `defmt`, `fluent-uri`, `lsp-types` |
| `block-buffer` | 0.10.4, 0.12.1 | `digest` |
| `constant_time_eq` | 0.4.2, 0.6.1 | `blake3` |
| `convert_case` | 0.10.0, 0.12.0 | `derive_more-impl` |
| `core-foundation` | 0.9.4, 0.10.1 | `system-configuration` |
| `cpufeatures` | 0.2.17, 0.3.1 | `sha1`, `sha2` |
| `crypto-common` | 0.1.7, 0.2.2 | `digest` |
| `defmt` | 0.3.101, 1.2.0 | `faster-hex` |
| `digest` | 0.10.7, 0.11.3 | `sha1`, `sha2` |
| `embedded-io` | 0.4.0, 0.6.1 | `postcard` |
| `fluent-uri` | 0.1.4, 0.4.1 | `lsp-types` |
| `getrandom` | 0.2.17, 0.3.4, 0.4.3 | `ahash`, `const-random-macro`, `jsonschema`, `jsonschema-value`, `rand_core`, `referencing` and 2 more |
| `hashbrown` | 0.14.5, 0.16.1, 0.17.1 | `clru`, `dashmap`, `gimli`, `gix-imara-diff`, `hstr`, `ordered-multimap` and 1 more |
| `itertools` | 0.13.0, 0.14.0 | `bindgen` |
| `jiff` | 0.2.46, 1.0.2 | `jaq-std` |
| `jiff-core` | 0.1.8, 1.0.1 | `jiff`, `jiff-static` |
| `jiff-static` | 0.2.46, 1.0.2 | `jiff` |
| `jiff-tzdb` | 0.1.10, 1.0.0 | `jiff-tzdb-platform` |
| `jiff-tzdb-platform` | 0.1.3, 1.0.0 | `jiff` |
| `libloading` | 0.8.8, 0.9.1 | `clang-sys` |
| `lock_api` | 0.4.14, 0.5.0 | `dashmap`, `parking_lot` |
| `miniz_oxide` | 0.8.9, 0.9.1 | `exr`, `png` |
| `nix` | 0.31.4, 0.32.0 | `russh-cryptovec` |
| `nom` | 7.1.3, 8.0.0 | `asn1-rs`, `cexpr`, `der-parser`, `lber`, `ldap3`, `rusticata-macros` and 1 more |
| `num-bigint` | 0.4.8, 0.5.1 | `der-parser`, `fraction`, `jaq-json` (workspace), `num`, `num-rational`, `nurt-node-bindings` (workspace) and 8 more |
| `parking_lot` | 0.12.5, 0.13.0 | `crossterm`, `hickory-resolver`, `moka`, `nurt-ps-bcl` (workspace), `nurt-ps-cmdlets` (workspace), `nurt-ps-runtime` (workspace) and 2 more |
| `parking_lot_core` | 0.9.12, 0.10.0 | `dashmap`, `parking_lot` |
| `quick-error` | 1.2.3, 2.0.1 | `rusty-fork` |
| `r-efi` | 5.3.0, 6.0.0 | `getrandom` |
| `rand` | 0.8.8, 0.9.5, 0.10.4 | `phf_generator`, `rust_decimal` |
| `rand_chacha` | 0.3.1, 0.9.0 | `rand` |
| `rand_core` | 0.6.4, 0.9.5, 0.10.1 | `rand`, `rand_chacha` |
| `redox_syscall` | 0.5.18, 0.9.5 | `parking_lot_core` |
| `sha1` | 0.10.7, 0.11.0 | `swc_ecma_transforms_react` |
| `sha2` | 0.10.9, 0.11.1 | `cranelift-codegen`, `wasmtime-internal-cache` |
| `shlex` | 1.3.0, 2.0.1 | `bindgen` |
| `siphasher` | 0.3.11, 1.0.4 | `swc_common` |
| `syn` | 2.0.119, 3.0.10 | `asn1-rs-derive`, `asn1-rs-impl`, `ast_node`, `bindgen`, `curve25519-dalek-derive`, `delegate` and 23 more |
| `synstructure` | 0.13.2, 0.14.0 | `asn1-rs-derive` |
| `untrusted` | 0.7.1, 0.9.0 | `aws-lc-rs` |
| `weezl` | 0.1.12, 0.2.1 | `gif`, `tiff` |

The 19 packages `windows`, `windows-collections`, `windows-core`, `windows-future`, `windows-link`, `windows-numerics`, `windows-result`, `windows-strings`, `windows-sys` (four versions: 0.52.0, 0.59.0, 0.60.2, 0.61.2), `windows-targets`, `windows-threading` and the eight `windows_*` target packages exist in two versions because the workspace uses `windows` 0.62 and `windows-sys` 0.61 while `cross-krb5`, `windows-targets` and other external crates still use 0.61 or 0.52 to 0.60. They only enter the build for Windows targets.

## Not changed in 0.1.10

- **Two crypto providers.** The tree of `nurt-ffi` holds `ring` 0.17.14 and `aws-lc-sys`: the workspace selects `aws-lc-rs` for `rustls`, `russh` and `ldap3`, while `ureq` enables `ring` through its features `_ring` and `_rustls`. Dropping `ring` means configuring `ureq` without a provider (`rustls-no-provider`) and giving it the `aws-lc-rs` provider in the code of `nurt-net`, `nurt-git-transport`, `nurt-npm` and `nurt-ps-bcl`. That changes the TLS code of the network commands, so it needs the approval of Danaco Official and a test against real servers; it would remove `ring` from the library.
- **Features of `image`, `zip`, `sevenz-rust2`, `gix` and `jaq-std`.** Each feature enables a format or a function that a command offers (`info` on images, archives of every method, Git operations, the time functions of `jaq`). Removing a feature removes the format or the function, so it is a change of what the program does and not a cleanup.

## Measuring again

```sh
cargo metadata --offline --format-version 1 > metadata.json
```

The duplicates are the names that occur with more than one version in `packages`; the dependents of a version are the packages whose `resolve.nodes[].deps` name it.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
