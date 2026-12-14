---
command: <command>
group: <group>
summary: <the summary of the command in the catalog>
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/_template.md -->
<!-- Responsibility:   Template of a command reference page: front matter, parameters, result fields, errors and examples. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# <command>

## Synopsis

```text
<generated from the catalog: one line per form, in variant A>
```

## Description

<What the command does. How the targets are computed. Behaviour on empty
input. Differences between the forms.>

## Parameters

<generated from the catalog: name, type, default, description; required
parameters first; descriptions may be extended here>

| Parameter | Type | Default | Description |
|---|---|---|---|
| `<name>` | `<type>` | `<default>` | <description> |

## Input and output

<generated from the catalog: accepted and produced record kinds, per form>

## Effect

<generated from the catalog: category, effect, reversibility, external
programs; followed by written notes on trash behaviour and reversibility
conditions>

## Examples

<Sentence that says what the first example does.>

```nurt example
<program in variant A>
```

```text expected
<fragment of the text result>
```

<Sentence that says what the second example does.>

```nurt example
<program in variant A>
```

<Sentence that says what the third example does.>

```nurt example
<program in variant A>
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_<CODE>` | <meaning> | <fix> |

## Related

<Related commands and guides, such as `help skill: "text-editing"`.>

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
