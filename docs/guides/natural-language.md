---
name: natural-language
description: Commands written as a sentence in Polish or in English, the program each becomes, and the choices Nurt offers when a sentence has several meanings.
commands: [find, search, summarize, project.check, context]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/natural-language.md -->
<!-- Responsibility:   Guide: sentences in Polish and in English that Nurt turns into programs with rules and a dictionary of intents, with no language model. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# natural-language

A text that is not a program and has the form of a sentence runs as the program
that the rules of Nurt give it. The rules and the dictionary of intents are part
of the engine: no language model takes part, and the same sentence gives the
same program on Linux, macOS and Windows. The program is an ordinary program,
which the binder checks like any other, and the text of the result names it in
the line `ran:` when no correction explains it.

## Sentences that Nurt understands

```text
pokaż 10 największych plików w crates
show the 10 largest files in crates
ile plików rust w crates
how many python files in src
pokaż pliki większe niż 1mb w docs
show files changed in the last 7 days in src
ile wierszy kodu rust ma każdy katalog w crates
what failed
zbuduj i przetestuj
```

| The sentence names | The program |
|---|---|
| the largest, smallest, newest or oldest files, with a number | `find "P" type: file \|> sort size order: desc \|> first N` |
| how many files or directories | `find "P" type: file \|> count` |
| files larger than a size, or changed in the last days or hours | `filter size > 1mb`, `filter modified > ago(7d)` |
| lines of code, in total or for each directory | `search /^/ "P" glob: "**/*.rs" \|> summarize by: directory` |
| what changed, what failed, the session | `@changed \|> sort path`, `@failed \|> first 20`, `context` |
| how many files changed, how many calls failed | `@changed \|> count`, `@failed \|> count` |
| build, lint or test | `project.check steps: [build, test]` |

`P` is the text after a word of place (`w`, `in`), or the first path of the
sentence, and `.` without one. A language (`rust`, `python`, `typescript`,
`javascript`, `go`, `java`) or a name of a file (`main.rs`) selects the files.

## The answer in sentences

The text of the result of a sentence starts with a short answer in the language
of the sentence, at most 300 characters, and the details follow:

```text
Liczba wyników: 10; pierwszy: /src/main.rs (41.2 KiB).
```

The call parameter `answer` decides for any program: `answer: true` opens the
result of an ordinary program with the answer too (in the language of the
parameter `language`, English by default), and `answer: false` takes it from a
sentence. Without the parameter a sentence is answered and no other program is.

## A sentence with several meanings

A question about lines of code that names no language has one program for each
of `rs`, `py`, `ts` and `go`. Nurt does not run any of them: the error lists the
programs as `candidates`, each with a sentence that says what it does. The
call parameter `accept` with the identifier of a candidate, for example
`accept: "c1"` in place of `program`, runs the one that was chosen.

## A sentence that no rule understands

The error of the parsing of the text stays as it is, and the sentence is never
changed into a program that it does not say.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
