<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/reference/extensions.md -->
<!-- Responsibility:   Reference of extensions: the directory and manifest that add commands, document formats and grammars. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Extensions

Extensions add commands, document formats and grammars to Danaco Nurt without
changing the program. An extension is a directory with a manifest
`nurt-ext.toml` and a WebAssembly component, or, when the configuration allows
it, a native library.

## Extension directory

| Item | Value |
|---|---|
| Configuration key | `ext.dir` (string, path) |
| Environment variable | `NURT_EXT_DIR` |
| Default | `ext` in the configuration directory |
| Relative value | resolved against the configuration directory |
| Layout | one subdirectory per extension, named after the extension |

The key `ext.native` (boolean, default `false`) allows native extension
libraries. Native libraries are available only in builds with the `native`
feature.

## Installation, removal and listing

| Operation | Behaviour | Errors |
|---|---|---|
| install | Reads and checks the manifest of a source directory, checks that every file it names exists, copies the directory to `<ext.dir>/<name>` through a staging directory and switches it in by rename. An installed version is replaced only on request. | `E_CATALOG` (rejected manifest), `E_NOT_FOUND` (manifest or named file missing), `E_EXISTS` (installed, replacement not requested), `E_UNSUPPORTED` (symbolic link or special file in the source, native extension not allowed), `E_INVALID_VALUE` (the source directory holds `<ext.dir>`), `E_IO` |
| remove | Deletes `<ext.dir>/<name>`, usable or not. | `E_INVALID_VALUE` (malformed name), `E_NOT_FOUND`, `E_IO` |
| list | Lists every subdirectory of `ext.dir` in name order with name, directory, version, API version, kind and full command names. An unusable extension is listed with the member `problem`. | `E_IO` |

An interrupted installation leaves the previous version in place. Directories
whose names start with `.` are staging areas and are not listed; every
installation uses a staging directory of its own, so installations of one
extension do not overwrite each other's copies.

## Packages

`nurt ext` installs an extension from more than a directory. The source of
`ext install` is one of:

| Source | Form | Integrity |
|---|---|---|
| Directory | `./pack` | None: the account trusts the directory. |
| Archive file | `./pack-1.2.0.tar.gz`, `.tgz` or `.tar` | The SHA-256 digest of the file when `--sha256` is given. |
| Address | `https://host/path/pack-1.2.0.tar.gz` | `--sha256` is required. |
| Git repository | `git+https://host/repo.git#REV` | The commit is recorded in the lock file; `REV` is a branch, a tag or a commit and defaults to `HEAD`. |
| Registry | `NAME` or `NAME@REQUIREMENT` | The SHA-256 digest of the index entry, and the signature of the entry when trusted keys exist. |

An archive holds the files of the extension at its root or inside one
directory. The unpacking accepts regular files and directories only; an entry
with an absolute path or a `..` component, a link or a special file is
refused with `E_UNSUPPORTED`, and the archive is refused with `E_LIMIT` above
256 MiB, 512 MiB unpacked or 10 000 entries. The unpacked directory is
installed as a directory is: the manifest is checked, the copy is made in a
staging directory and switched in by rename.

### Registry

A registry is a directory of static files served over HTTPS. The address of
the registry is `--registry URL` or the environment variable
`NURT_EXT_REGISTRY`. The file `URL/NAME/index.toml` lists the versions of the
extension `NAME`:

```toml
format = "nurt-ext-index/1"
name = "acme"

[[version]]
number = "1.2.3"
url = "acme-1.2.3.tar.gz"
sha256 = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
signature = "-----BEGIN SSH SIGNATURE-----\n…\n-----END SSH SIGNATURE-----\n"
```

`url` is an address or a path relative to the directory of the index file;
`signature` is optional. `REQUIREMENT` is a requirement of Semantic
Versioning 2.0.0 (`1.2`, `^1.2.3`, `>=1.2, <2`, `*`); without one the highest
version is chosen. A version with a pre-release identifier is chosen only when
the requirement names a pre-release. The version of the manifest of the
downloaded archive must equal `number`.

### Signatures and trusted keys

A signature is an SSH signature with the namespace `nurt-ext` over the bytes of
the archive, in the armored form that `ssh-keygen -Y sign -n nurt-ext FILE`
writes. The file `trusted-keys` in the extension directory lists the public
keys that may sign extensions, one OpenSSH public key per line; lines that are
empty or start with `#` are ignored. `ext trust KEY` adds a key given as text
or as a file and `ext trust --list` shows the keys with their fingerprints.

When the file lists at least one key, a registry entry without a signature, a
signature of another key or a signature that does not verify is refused with
`E_PERMISSION`. `--signature FILE` checks the same for an archive file or an
address. Without trusted keys a signature is not checked, and the result of
the installation says `unsigned`.

### Lock file

`ext install SOURCE` records the installed package in the file `.nurt.ext.lock`
of the current directory, and `ext remove` deletes the entry; `--no-lock`
leaves the file as it is. The file is TOML:

```toml
format = "nurt-ext-lock/1"

[[package]]
name = "acme"
version = "1.2.3"
source = "registry+https://example.org/ext"
requirement = "^1.2"
url = "https://example.org/ext/acme/acme-1.2.3.tar.gz"
sha256 = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
signer = "SHA256:3ZkQpYF9n0u1f9Qm6mT4F5oS0w2s2O9z0b1o3Ew9XzI"
```

`source` is the source as given, with the registry address after
`registry+`; `requirement` is kept for registry packages; `url` is the
resolved address of the archive; `sha256` is the digest of the archive; `rev`
is the commit of a Git source; `signer` is the fingerprint of the key whose
signature was verified. Unknown keys are rejected.

`ext install` without a source installs the packages of the lock file exactly:
each archive is fetched from its `url` or `source` and refused with
`E_PERMISSION` unless its digest equals `sha256` (a Git source unless its
commit equals `rev`). A package whose installed version equals the locked one
is not fetched again. `ext update [NAME]` resolves the registry packages of the
lock file again within their `requirement`, installs the newer versions and
rewrites the lock file. A package that was installed from a directory is
recorded as `path:` and installed again only when that directory still exists.

### Commands

```text
nurt ext install [SOURCE] [--replace] [--sha256 HEX] [--signature FILE] [--registry URL] [--no-lock]
nurt ext update [NAME] [--registry URL]
nurt ext remove NAME [--no-lock]
nurt ext list [--format text|json]
nurt ext trust KEY | FILE | --list
```

Installing a package from an address, a Git repository or a registry runs
programs and reads the network, so it is not part of the operations that the
trash can undo: the installed directory is removed with `ext remove`. The
download itself is the command `http.download` and appears in the trash.

### Trust

Installation of a directory does not verify a signature or a checksum of the
source: the account that installs an extension trusts its source directory.
The sources of a package are verified as above. A WebAssembly
extension runs in a sandbox of the WebAssembly runtime and reaches files only
through the host calls below, within `permissions.read` and
`permissions.write`; the grants are checked when the extension asks for a
path and again when its writes are applied. This sandbox is a property of the
runtime and differs from the copy-on-write layer of `run … sandbox: true`.
A native extension runs in the process of the engine without such
restrictions, which is why `ext.native` is off by default.

## Manifest

```toml
[ext]
name = "acme"
version = "1.2.0"
api = "nurt:ext@1.0"
kind = "wasm"
wasm = "acme.wasm"
description = "Checks of acme files"

[[stage]]
name = "lint"
summary = "Reports problems of acme files."
input = ["entry"]
output = ["finding"]

[[stage.param]]
name = "strict"
type = "bool"
summary = "Reports style problems too."

[[format]]
id = "acme-conf"
extensions = ["acmeconf"]

[[grammar]]
language = "acme"
extensions = ["acme"]
wasm = "grammar/acme.wasm"

[permissions]
read = ["${project}"]
write = []
network = []
```

Unknown keys are rejected.

### Section `[ext]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `name` | string | required | Extension name and command prefix: lowercase ASCII letters, digits and `_`, starting with a letter, at most 64 bytes. Must not be a group, command or command prefix of the core. |
| `version` | string | required | Version of the extension, Semantic Versioning 2.0.0. |
| `api` | string | required | Required interface version, `nurt:ext@MAJOR.MINOR`; a patch number is accepted and ignored. |
| `kind` | `"wasm"` \| `"native"` | required | Distribution form. |
| `wasm` | string | none | Component file; required for `kind = "wasm"`. |
| `library` | string | none | Library file; required for `kind = "native"`. |
| `description` | string | none | One-line description; the summary of the command group. |

File names are relative paths inside the extension directory; `..`, absolute
paths and root prefixes are rejected.

### Entries `[[stage]]`

Each entry declares the command `<ext.name>.<name>`.

| Key | Type | Default | Meaning |
|---|---|---|---|
| `name` | string | required | Command name without the prefix; same rules as `ext.name`. |
| `summary` | string | generated | One-line description. |
| `input` | array of strings | `[]` | Accepted record kinds; `any` accepts every kind. |
| `output` | array of strings | `[]` (any kind) | Produced record kinds. |
| `source` | boolean | `false` | The command can start a pipeline. A command with an empty `input` must be a source. |
| `writes` | boolean | `false` | The command changes files; requires a non-empty `permissions.write`. |
| `network` | boolean | `false` | The command contacts the network; requires a non-empty `permissions.network`. |
| `param` | array of tables | `[]` | Parameters, with the keys of a parameter of the command catalog. |

A command without `writes` is a read stage of category `transform` (or
`source` without input). A command with `writes` is a change stage with a
reversible local effect.

### Entries `[[format]]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `id` | string | required | Format identifier: lowercase ASCII letters, digits, `_` and `-`. |
| `extensions` | array of strings | `[]` | File name extensions without the leading period. |
| `editable` | boolean | `false` | Keys can be changed with the layout preserved. |

### Entries `[[grammar]]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `language` | string | required | Language identifier; same rules as `format.id`. |
| `extensions` | array of strings | `[]` | File name extensions without the leading period. |
| `wasm` | string | required | Grammar component file. |
| `tags` | string | none | Tag query file. |
| `locals` | string | none | Local scope query file. |

### Section `[permissions]`

| Key | Type | Default | Meaning |
|---|---|---|---|
| `read` | array of strings | `[]` | Directories the extension may read. |
| `write` | array of strings | `[]` | Directories the extension may change; also readable. |
| `network` | array of strings | `[]` | Hosts the extension may contact. |

A directory is absolute or starts with a placeholder:

| Placeholder | Value during an execution |
|---|---|
| `${project}` | Base directory of the request. |
| `${home}` | Home directory of the account. |
| `${temp}` | Temporary directory. |
| `${ext}` | Directory of the extension. |

An entry whose placeholder has no value grants nothing. A path is granted when
it lies below a granted directory both as written and with symbolic links
resolved. Paths with `..` components and relative paths are refused.

## Interface versions

The host implements `nurt:ext@1.0`. A manifest is accepted when its major
version equals the major version of the host and its minor version is not
newer. Any other version fails installation with `E_CATALOG` and the message
names both versions.

## WebAssembly interface

The component implements the world `extension` of the package
`nurt:ext@1.0.0`:

```wit
package nurt:ext@1.0.0;

interface host {
    record failure {
        code: string,
        message: string,
    }

    enum log-level {
        error,
        warn,
        info,
        debug,
        trace,
    }

    read-file: func(path: string) -> result<list<u8>, failure>;
    list-dir: func(path: string) -> result<list<string>, failure>;
    write-file: func(path: string, content: list<u8>) -> result<_, failure>;
    log: func(level: log-level, message: string);
}

interface stage {
    run: func(command: string, args: string, input: list<string>) -> result<list<string>, string>;
}

world extension {
    import host;
    export stage;
}
```

### Function `stage.run`

| Parameter | Type | Value |
|---|---|---|
| `command` | string | Full command name, `<extension>.<name>`. |
| `args` | string | JSON object from parameter name to value; parameters without a value are left out. Per-record expressions are evaluated once, without a record. |
| `input` | list of strings | Input records, one JSON document each. |

Result: the output records, one JSON document each, or a message describing
why the command failed.

A record has the JSON form `{"kind": "<record kind>", "fields": {...}}` with
field values in plain JSON (texts, numbers, booleans, lists and objects).
Members other than `kind` and `fields` are rejected.

### Host calls

| Call | Access | Result |
|---|---|---|
| `read-file` | below `permissions.read` or `permissions.write` | Whole file content, at most `limits.max_file_bytes_text` bytes. |
| `list-dir` | below `permissions.read` or `permissions.write` | Entry names in byte order. |
| `write-file` | below `permissions.write`, commands with `writes = true` | The write is recorded, not performed. The preview shows it as a change; the apply step writes it through the trash, so the change can be undone. The recorded writes of one call hold at most `limits.max_file_bytes_text` bytes together; a further write is refused with `E_LIMIT`. |
| `log` | always | Adds a `log` event with the command as source. |

A refused call returns `failure` with the code `E_PERMISSION`, `E_PATH_RELATIVE`,
`E_NOT_FOUND`, `E_LIMIT` or `E_IO`. When the command then fails, the error of
the command is the refused call.

### Limits

| Limit | Value | Error |
|---|---|---|
| Execution fuel per call | 10 000 000 000 units, about one per instruction | `E_LIMIT` |
| Linear memory per instance | 512 MiB | `E_STAGE_FAILED` |

Every call runs in a new instance; no state survives between calls.

## Native libraries

A native extension is a shared library exporting three C functions:

```c
uint32_t nurt_ext_api(void);
int32_t nurt_ext_run(const uint8_t *request, size_t request_len,
                     uint8_t **response, size_t *response_len);
void nurt_ext_free(uint8_t *response, size_t response_len);
```

| Function | Contract |
|---|---|
| `nurt_ext_api` | Returns the interface version as `MAJOR << 16 \| MINOR`. |
| `nurt_ext_run` | Receives the JSON object `{"command", "args", "input"}` and stores a response allocated by the library. Status 0 with `{"records": [...]}`; any other status with `{"error": "<message>"}`. |
| `nurt_ext_free` | Releases a response; called exactly once per response. |

Native code runs with the rights of the process, so the host cannot restrict
the paths it reaches. Native extensions load only with `ext.native = true` and
cannot declare commands with `writes = true`.

## Native function calls

A native extension can bind commands to functions of a library without a
function of the entry point above. The manifest names the library, the symbol
and the C signature of each command. The form needs a build with the feature
`native` and `ext.native = true`; its reasons and limits are in
[Security](../site/security.md).

```toml
[ext]
name = "mathlib"
version = "1.0.0"
api = "nurt:ext@1.0"
kind = "native"
system_library = "libm.so.6"
description = "Functions of the C mathematical library"

[[stage]]
name = "hypot"
summary = "Length of the hypotenuse of a right triangle."
source = true

[[stage.param]]
name = "x"
type = "number"
required = true
position = 1

[[stage.param]]
name = "y"
type = "number"
required = true
position = 2

[stage.call]
symbol = "hypot"
args = ["f64", "f64"]
returns = "f64"
```

| Key | Type | Meaning |
|---|---|---|
| `ext.library` | string | Library file inside the extension directory. |
| `ext.system_library` | string | File name that the loader of the system resolves, such as `libm.so.6`, `libm.dylib` or `ucrtbase.dll`: letters, digits and `.`, `_`, `-`, `+`, no path. Exactly one of `library` and `system_library` is given. |
| `stage.call.symbol` | string | Name of the function: a C identifier of at most 128 characters. |
| `stage.call.args` | array of strings | C type of each parameter, in the order of the `[[stage.param]]` entries. |
| `stage.call.returns` | string | C type of the result, default `void`. |

Types of `args`: `i32`, `i64`, `u32`, `u64` (the parameter is an integer in the
range of the type), `bool`, `f64` (a number), `text` (a text passed as a
`const char *` that ends with a NUL; a text with a NUL is refused) and
`buffer` (a text passed as two arguments, a pointer to its bytes and their
number as `size_t`). Types of `returns`: `void`, `i32`, `i64`, `u32`, `u64`,
`bool`, `f64` and `text`, a `const char *` that the library owns and keeps
valid until the next call, which is copied and never freed.

A signature is one of two classes. All parameters are integers, `bool`,
`text` or `buffer`, at most 6 machine words in all (`buffer` is two), and the
result is any type; or all parameters are `f64`, at most 4, and the result is
`f64`. Every other signature is refused when the manifest is read, with
`E_CATALOG`. A command that has `stage.call` is a source (`source = true`),
has no input kinds and cannot declare `writes` or `network`; an extension with
one such command has only such commands.

The command returns one record of the kind `map` with the member `value`: the
result, or `null` for `void`. A call is an external effect that cannot be
undone: the command is of the category `change` with the effect `external` and
the reversibility `irreversible`, the plan of a program does not call the
function, and the report names the call among the irreversible effects with the
kind `external_effect`. The call runs in the process of the engine and on the
thread that executes the program; a function that does not have the declared
signature, or that crashes, ends the process.

Errors: `E_CATALOG` for a rejected signature, `E_UNSUPPORTED` when the build
has no native extensions or `ext.native` is off, `E_TYPE` for an argument that
is not of the declared type, `E_INVALID_VALUE` for an integer outside the range
of its type or a text with a NUL, `E_NOT_FOUND` when the library or the symbol
cannot be found.

## Errors

| Code | Condition |
|---|---|
| `E_CATALOG` | Rejected manifest, interface version mismatch, core name, unusable component or library, missing export `nurt:ext/stage@1.0.0`, name taken in the registry. |
| `E_PERMISSION` | A host call reached a path outside the permissions. |
| `E_STAGE_FAILED` | The command returned a failure, trapped, returned an invalid record, or planned writes without `writes = true`. |
| `E_LIMIT` | The command used up its execution fuel. |
| `E_UNSUPPORTED` | Native extension not allowed or not built, or a native command declares `writes = true`. |
| `E_NOT_FOUND`, `E_EXISTS`, `E_IO` | Installation, removal and listing. |

## Examples

A read command of an extension in a pipeline:

```
find src -name '*.acme' |> acme.lint strict=true
```

Manifest of a command that changes files:

```toml
[ext]
name = "fmt"
version = "0.3.0"
api = "nurt:ext@1.0"
kind = "wasm"
wasm = "fmt.wasm"

[[stage]]
name = "apply"
input = ["entry"]
writes = true

[permissions]
write = ["${project}"]
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
