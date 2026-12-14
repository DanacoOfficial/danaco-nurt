<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/ps/README.md -->
<!-- Responsibility:   Documents the layout of the PowerShell conformance corpus. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# PowerShell conformance corpus

The corpus measures the compatibility of the PowerShell interpreter with
PowerShell 7.5. The specification is `spec/powershell.md`.

## Layers

| Layer | Content | Stored in the repository | Directory |
|---|---|---|---|
| T1 | tests of `PowerShell/PowerShell` at the tag `v7.5.0` | no; downloaded in continuous integration | none |
| T2 | scripts of the project with recordings of PowerShell 7.5 | yes | `t2/` |
| T3 | scripts of open projects and of this repository, with recordings | the list of sources and the recordings only; the scripts are downloaded | `t3/` |
| T4 | the Pester project, the genuine module under the interpreter | no | none |
| T5 | examples of the PowerShell documentation | no; input data in continuous integration | none |

## Files

| File | Content |
|---|---|
| `xfail.toml` | tests of T1 that are expected to fail, each with a reason |
| `must-pass.toml` | tests that must pass for the gate G3 |
| `t3-sources.toml` | projects of layer T3: address, tag, license, directories |
| `t2/<area>/<name>.ps1` | a script of layer T2 |
| `t2/<area>/<name>.golden` | recording of PowerShell 7.5 for the script |
| `t3/<project>/<name>.golden` | recording for a script of a T3 project, named like the script |

Areas of `t2/`: `tokenizer`, `operators`, `conversions`, `formatting`,
`errors`, `modules`, `classes`, `streams`.

## Recordings

A recording is a text file written by `tools/ps-oracle/record-output.ps1`. It
holds the sections `[meta]`, `[stdout]`, `[stderr]`, `[streams]` and
`[exit]`; the format is described in `tools/ps-oracle/README.md`. Recordings
are made on Linux, macOS and Windows runners
(`.github/workflows/ps-oracle.yml`). A recording that differs between systems
is stored with the suffix `.linux.golden`, `.macos.golden` or
`.windows.golden`; a recording without a suffix applies to every system.

Recordings are test data: they are kept byte for byte and carry no header.

## Running

The harness `crates/nurt-ps-pester/tests/pester_upstream.rs` downloads T1,
runs it with the built-in Pester subset, removes the excluded tags, and
compares the result with `xfail.toml` and `must-pass.toml`.

A test that fails and is not in `xfail.toml` fails the run. A test in
`xfail.toml` that passes also fails the run: the entry must be removed in the
same pull request.

## Excluded tags

Tests with the tags `RequireAdminOnWindows`, `RequireSudoOnUnix` and `Slow`,
and tests that use `Add-Type`, COM, `System.Reflection`, remoting or Windows
PowerShell 5.1, are excluded before the gates are computed.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
