<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/documents/README.md -->
<!-- Responsibility:   Documents the test data of structured documents and source code: corpora, conformance suites and differential results. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Document test data

Inputs and recorded results of the tests of structured documents (crate
`nurt-doc`) and of source code symbols (crate `nurt-code`). This directory
holds only data; the tests are targets of these crates.

| Directory | Content | Test targets |
|---|---|---|
| `corpus` | Sample documents by format: `csv`, `env`, `ini`, `json`, `jsonc`, `plist`, `properties`, `toml`, `xml`, `yaml`; sample source files in `code`; licences of the samples in `LICENSES.md`. | `nurt-doc`: unit test `formats::json::corpus_test` and the corpus tests of each format; `nurt-code`: `corpus` |
| `data` | `keypath` (key paths and expected values), `roundtrip` (edit round trips and `roundtrip-stats.json`), `xml-conformance` (`conformance.toml`), `xml-yq` (results of yq 4.53.6 and `yq-known-differences.txt`), `yaml-test-suite` (`yaml-test-suite-cases.tsv`). | `nurt-doc`: `keypath`, `roundtrip`, `ini_differential`, `xml_conformance`, `xml_corpus`, the YAML suites |
| `differential` | Results of yq by format in `yq/<format>.jsonl`; classified differences in `known-differences.toml`, explained in `known-differences.md`. | `nurt-doc`: `differential` |
| `query` | `differential.json`: named inputs and the expected result of every query. | `nurt-doc`: `query_differential` |
| `third_party` | Third-party suites: `json` (JSON Test Suite), `toml` (toml-test), `yaml` (YAML test suite). | `nurt-doc`: unit test `formats::json::corpus_test`, `toml_test`, the YAML suites |

## Running

```
cargo test -p nurt-doc --test differential
cargo test -p nurt-doc --test query_differential
cargo test -p nurt-code --test corpus
```

The shell scripts under `corpus/code` are samples, not scripts of the
repository: the shellcheck step of `.github/workflows/ci.yml` skips them.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
