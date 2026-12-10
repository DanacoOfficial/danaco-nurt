<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/language/README.md -->
<!-- Responsibility:   Documents the test data of the language: grammar, binding, correction, migration and language server. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Language test data

Inputs and expected results of the tests of the Nurt language. The tests
themselves are integration test targets of the crates named below; this
directory holds only data.

| Directory | Content | Test targets |
|---|---|---|
| `golden` | Golden files of the grammar: `ast` (syntax trees), `bound` (bound programs by notation variant), `invalid` (programs with expected errors), `hashes.tsv`; described in `golden/README.md`. | `nurt-syntax`: `lex_golden`, `parse_b_golden`, `parse_c_golden`, `print_golden`, `hash_golden`, `hash_bound`, `hash_variants`, `schema_golden`, `schema_bound`; `nurt-bind`: `bind_golden` |
| `bind` | `corpus`: type and value rules applied during binding; `golden-errors.tsv`: expected errors of the bound golden files. | `nurt-bind`: `corpus_bind`, `bind_golden` |
| `correction` | Correction corpora: `adversarial`, `bash`, `lexical`, `mutate`, `powershell`; the case format is `correction/format.md`. | `nurt-correct`: `adversarial_corpus`, `bash_corpus`, `lexical_corpus`, `lexical_hygiene`, `corpus_mutate`, `powershell_corpus`, `corpus_measures`; `nurt-bind`: `corpus_all` |
| `corpus/migrate` | Shell scripts and their expected Nurt programs for migration from bash and PowerShell. | `nurt-migrate`: `migrate` and the unit test `segment::differential_test`; `nurt-correct`: `bash_common` |
| `lsp` | `scenarios`: sessions of the language server with expected responses. | `nurt-langserver`: `lsp_scenarios`, `lsp_golden`, `lsp_correction` |

## Running

```
cargo test -p nurt-syntax --test parse_b_golden
cargo test -p nurt-bind --test bind_golden
cargo test -p nurt-correct --test bash_corpus
cargo test -p nurt-langserver --test lsp_scenarios
```

With `NURT_REGENERATE_GOLDEN=1` the target `bind_golden` writes the bound
golden files and `bind/golden-errors.tsv` again instead of comparing them.

The shell scripts under `corpus/migrate` are inputs, not scripts of the
repository: the shellcheck step of `.github/workflows/ci.yml` skips them.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
