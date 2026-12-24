<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/README.md -->
<!-- Responsibility:   Contents of the specification in the public repository. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-24 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Specification

**English** · [Polski](../pl/spec/README.md)

The specification defines the language and the formats that programs, tools and AI agents rely on. It is published under [CC BY 4.0](LICENSE).

| Language | |
|---|---|
| [Grammar](grammar.md) | the syntax of programs |
| [Values and records](records.md) | types, records and their fields |
| [Key paths](keypath.md) | addresses of values in documents |
| [Syntax trees](syntax-tree.md) | the formats `nurt-ast/1` and `nurt-bound/1` |
| [Glossary](glossary.md) | the terms of the documentation |

| Commands and results | |
|---|---|
| [Command catalog](catalog.md) | commands, parameters and their types |
| [Effect report](report.md) | the report and the request envelope |
| [Error codes](errors.md) | every code, its cause and the way out |
| [Trash](trash.md) | undo and the file system contract |
| [Configuration](configuration.md) | the keys, their defaults and precedence |
| [Recipes](recipes.md) | recorded programs |

| Existing scripts | |
|---|---|
| [bash and sh](shell-compat.md) | the shell interpreter |
| [PowerShell](powershell.md) | the PowerShell interpreter |
| [cmd](cmd.md) | the batch interpreter |
| [Node.js](node.md) | the Node.js host |

The machine-readable definitions are the JSON Schemas in [schemas](schemas), and [golden](golden) holds the reference files of every format.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
