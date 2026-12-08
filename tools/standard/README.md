<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tools/standard/README.md -->
<!-- Responsibility:   Describes the layer 1 checks of the project standard. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.8, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Check of the project standard (layer 1)

The directory holds the master copy of the check that the repository conforms to the Danaco project standard. The files `check-project-standard.py` and
`polish-members.txt` are identical in every Danaco repository: they are not changed locally. A change of a rule goes to the master in the program `git/`
of the repository `danaco-code-mcp` (`git/danaco_git/templates/repository/tools/standard`), and the server check (layer 2) detects a copy that differs from the master.

## Invocation

```text
python3 -I tools/standard/check-project-standard.py --full      # all rules (pre-push, CI, release)
python3 -I tools/standard/check-project-standard.py --staged    # fast subset for the staged changes (pre-commit)
python3 -I tools/standard/check-project-standard.py --timing    # time of every rule
```

Exit codes: 0 no violations or the mode `report`; 1 violations in the mode `block`; 2 error of the invocation or of the configuration.

## Configuration

| File | Content |
|---|---|
| `.github/project-standard.json` | `profile` (equal to the property `profil` of the GitHub repository), `mode` (`report` or `block`), `host_independent` (global repository: server paths are forbidden), `root_allow` and `case_exempt` (patterns of the allowed entries) |
| `.github/standard-exceptions.tsv` | exceptions: rule, path pattern, justification (a line without a justification is an error) |

## Rules

| Identifier | Checks | Pre-commit |
|---|---|---|
| `layout.required` | directories and files that the profile requires | no |
| `layout.root-entries` | the root holds only the entries of the profile pattern and of the tools | no |
| `layout.nesting` | no `docs/**/docs`, `deploy/**/deploy`, `deploy/systemd` | yes |
| `naming.language` | name members in English (the list `polish-members.txt`) | yes |
| `naming.case` | lower case letters, digits, hyphens, dots and underscores | yes |
| `transient.extension` | no files `*.bak`, `*.old`, `*.orig`, `*.tmp`, `*.log`, `*.out` | yes |
| `transient.name` | no working names (`tmp`, `scratch`, `draft`, `notes`, `test1`, `copy`, `kopia`) | yes |
| `docs.phase-document` | no phase documents (report, status, plan, brief, order, protocol, dates in the name, a journal with times) | yes |
| `scripts.unreferenced` | a script outside `tools/`, `scripts/`, `deploy/steps/`, `.githooks/`, `tests/` that nothing refers to | yes |
| `worktree.untracked` | no untracked files that are not ignored | no |
| `host.paths` | in a global repository: no server paths, host names or account directories | yes |
| `headers.required` | a header (three lines of the legal notice and the fields Module, Responsibility, Dependencies, Author, Version, License) and a footer (three comment lines) in every source file, script, configuration with comments and document; in pre-commit only the changed files | yes |
| `migrations.applied-changed` | the content of a migration (directories `migrations`, `drizzle`, `alembic`, `flyway`, `db/migrate`) that exists in the newest release tag or in `origin/main` does not change, and the file does not disappear; the finding names the first changed line and the command that restores the content | yes |

A line with the mark `standard-ok` is skipped by the content rules.

## Headers and footers

The rule `headers.required` and the tool `add-headers.py` skip by default the database migrations (`migrations/**`, `drizzle/**`, `alembic/**`, `flyway/**`, `db/migrate/**`: an applied migration has a checksum, so an added header blocks the deployment), fixtures and test data (`fixtures/**`, `testdata/**`, `seed/**`, `__snapshots__/**`) and data files (`*.csv`, `*.tsv`, `*.ndjson`, `*.jsonl`); the entries `header_exempt` of the configuration are added to this list. The rule also skips files without comments (JSON, `LICENSE`, `NOTICE`), empty files, generated files (the mark `@generated`, `Code generated … DO NOT EDIT`
in the first 12 lines) and minimized files (a line longer than 3000 characters), and the files of the field `header_exempt` in `.github/project-standard.json`
(fnmatch patterns, for example `vendor/**`, `**/fixtures/**`, `**/*.lock`). The comment syntax follows from the type of the file: `#`, `<!-- -->`, `//`, `/* */`, `--`.

```text
python3 -I tools/standard/add-headers.py                        # preview: list of files and changes
python3 -I tools/standard/add-headers.py --write               # write: adds the missing header, fields and footer
python3 -I tools/standard/add-headers.py --write src/a.py      # only the named files
```

The options `--year`, `--version` and `--date` set the year of the legal notice and the field Version of new headers. The field Responsibility gets a general
description that the author of the change makes precise. A file with a legal notice of another party (`Copyright` of another entity) is reported by the tool for a manual fix and is not changed.

---

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
