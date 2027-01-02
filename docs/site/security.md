---
title: Security
order: 12
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/security.md -->
<!-- Responsibility:   Security of Danaco Nurt: how to report a vulnerability and the guarantees of the console. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Security

## Reporting a vulnerability

Suspected vulnerabilities are reported by e-mail to `support@danaco-group.pl` with a subject that starts with `[security] nurt`, not in a public issue. The policy, the scope and the handling times are in [SECURITY.md](https://github.com/DanacoOfficial/danaco-nurt/blob/main/SECURITY.md).

## Properties of the shell

| Property | Description |
|---|---|
| Check before effect | Names, parameters and types are validated against the catalog before any effect takes place |
| No shell | Programs do not pass through a shell; a path is one value and is not split or expanded |
| One effect per pipeline | A pipeline with more than one changing or running stage is rejected with `E_ONE_EFFECT`; every line of a program is an operation of its own, and the call parameter `script: false` accepts one |
| Report | Each run reports its targets, unusual effects and irreversible effects |
| Trash | Changes to files are recorded and can be undone within the retention limits |
| Secrets | Parameters marked `secret` in the catalog are masked in the log, the report and printed trees |
| Project files | A project file cannot grant itself trust; the keys that widen trust are ignored in `.nurt.toml` |

## Privilege elevation

A call may ask for the rights of the administrator with the call parameter `privilege` (`account`, `elevated`, `auto`) and for another account with `as_user`. Nurt applies no policy of its own: the decision belongs to the embedding engine, which sets `privilege.allowed = false` to refuse `elevated` and `auto` with `E_PRIVILEGE` and the reason `disabled_by_configuration`. A project file cannot set `privilege.*`.

| Backend | How it works |
|---|---|
| `self` | the process already is the administrator; the operation runs in the same process |
| `sudo`, `doas`, `run0` | `nurt elevated-exec` is started with the rights of the administrator and reads one request in the request format of the protocol on its standard input; no shell text is built and no password is asked (`-n`, `nopass`, `--no-ask-password`) |
| `broker` | the elevation service of Windows, `NurtElevation`, which an administrator installs for named accounts; it starts `nurt elevated-exec` with the elevated token of the account that asked, without the question of User Account Control; on other systems it is reported as `not_installed` |

The order and the set of backends come from `privilege.backends`. Access control is that of the operating system: an account that may run `nurt` through `sudo`, `doas` or `run0` is administrator-equivalent, as with those programs. The elevated process refuses to run unless its identity is the administrator (or the account named by `as_user`), writes its trash entry to the trash of the account that asked, with the rights of that account (on Linux through the file system identity of the thread, on macOS through descriptors that are checked and handed to the account with `fchown` before anything is written; on Windows it is the same account), and returns the report, which states `elevated: true` and the `backend`.

### The elevation service of Windows

A console of an administrator that is not elevated runs with a filtered token. `nurt service install --elevation`, run once in an elevated console, installs the service that runs single requests of Nurt with the full token of the same account. The installation is the same decision as a rule `NOPASSWD` of `sudo`: every program that runs as a named account can then have a request of Nurt run with the rights of the administrator. The service is therefore never installed by the installers of Nurt, and an account that should be asked each time uses an elevated console instead.

| Bound | How it is kept |
|---|---|
| Who may ask | only the accounts named at the installation, and only from this computer: they are the access list of the pipe `\\.\pipe\nurt-elevation` and part of the configuration of the service, which only an administrator changes |
| What the account gets | the elevated token of its own logon; an account that is not an administrator of the computer is refused, and no request runs as `SYSTEM` |
| Which processes may ask | no process with a low integrity level, a restricted token or an application container |
| What the service runs | its own copy of the program in the directory of the programs, where only an administrator writes, with the one argument `elevated-exec` |
| Whom the caller trusts | a pipe that `SYSTEM` owns; a pipe of another program under the same name is refused |

A request still needs the approval of the call (`approve`), is recorded in the log of the account with `elevated: true` and `backend: broker`, and is undone by `undo` through the same service.

The properties that matter for a permission policy of a host program are returned by `nurt check`; see [Integration](integration.md).

## Copy-on-write layers

`run` with `sandbox: true` runs a program in a copy-on-write layer on Linux: its writes land in the layer, and the real files change only when `sandbox.commit` moves the chosen changes through the trash. The layer is not a security sandbox. It keeps a program from changing files by accident; it does not contain a hostile program.

| The layer gives | The layer does not give |
|---|---|
| writes, removals and changes of attributes kept out of the real files until a commit | protection of the files that the account can read |
| its own mount, process and, with `sandbox_net: block`, network namespaces | protection against a bug of the kernel, reachable from a user namespace |
| hidden state directory of Nurt, runtime directory of the account, agent of SSH and paths of `sandbox.mask` | protection against a socket of a system service that is not masked |
| a seccomp filter that refuses the loading of kernel modules, `bpf`, `io_uring` and new namespaces | protection of the network with `sandbox_net: log` or `allow` |

Untrusted code runs in a virtual machine. An escape from a layer that changes a real file without a commit is reported as a vulnerability.

## Native code and foreign function calls

The language has no command that loads a library and calls a function of it, and no parameter that names a library in a program. The reasons follow from the properties of the shell above:

| Property | What a call of an arbitrary C function would do |
|---|---|
| Check before effect | The catalog types every parameter, but nothing can check the signature of a C function against its library: a wrong argument is a memory error of the engine, not an error code. |
| Report | The effect of a foreign call is unknown to the engine, so the report could not name its targets. |
| Trash | A foreign function writes to memory, files and devices that the trash does not see, so nothing can be undone. |
| Project files | A program or a project file would choose the code that runs in the process of the engine, a grant that a project file cannot give itself. |
| No shell | The process of the engine, which holds the trash and the session, would run code that it cannot limit. |

The nearest forms that keep the properties are, from the safest:

| Form | Isolation | Reported as |
|---|---|---|
| A WebAssembly extension | The sandbox of the WebAssembly runtime, not the copy-on-write layer of `run`; files only through the host calls, within `permissions`; writes through the trash. | The commands of the extension, with the changes they plan. |
| `run` with a program that wraps the library | A process of its own, with limits (`timeout`, `max_memory`) and detection of the files it changes. | The `exec` record and the changes found. |
| A native extension library with the fixed entry point `nurt_ext_run` | The process of the engine; allowed only with `ext.native = true`. | The commands of the extension; commands with `writes` are refused. |
| A native extension with a declared function binding (`[stage.call]`) | The process of the engine; allowed only with `ext.native = true` and a build with the feature `native`. | A command that is an external effect and is irreversible: the report lists it among the irreversible effects; it needs an approval only when it runs with elevated rights. |

The binding is declared by the account that installs the extension, in the manifest `nurt-ext.toml`, and covers a fixed set of types: integers, `bool`, `f64`, a text passed as a `const char *` or as a pointer and a length, and a result that is one of these or a text that the library owns. It has no structures, callbacks, variadic functions or output buffers. The signature is the declaration of the account: a function that does not have it is a defect of the extension, as in any native extension, which is why the form is off by default and every call is reported as an irreversible effect. The rules of the binding are in [Extensions](../reference/extensions.md).

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
