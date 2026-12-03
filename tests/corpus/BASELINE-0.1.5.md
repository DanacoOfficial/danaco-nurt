# Baseline of the shell replacement measures: Danaco Nurt 0.1.5

This file records the values of M1, M2 and M3 for the release 0.1.5, the reference point of the release 0.1.6. The measures are defined in `docs/conventions/shell-replacement-measures.md`.

## Status

The values are not recorded yet. The measure starts one process of `nurt` for each command and script of the corpus, and the order of Danaco Official of 2026-12-03 forbids running programs during the build of the release 0.1.6. The full check of the release 0.1.6 runs the measure once, before the merge to `main`, with the executable of the release 0.1.5, and replaces the section "Measured values" with its text report.

## Reference measurement of the global corpus

Before the program `shell-replacement` existed, the release 0.1.5 was measured on a larger corpus: 276688 records, that is the transcripts above and public sources (SWE-agent, SWE-smith, OpenHands and OpenThoughts trajectories, Terminal-Bench, NL2Bash, tldr-pages, GitHub Actions workflows, PowerShell repositories and `scripts` of npm packages). The measurement translated a sample of 65808 distinct units with `nurt migrate` and the method `correct` of `nurt serve`, weighted the units back to the full corpus, and ran nothing of it. Its classes are `a` (native), `b` (native with a stated assumption), `c` (`run` of an external program without a shell), `d` (only through a shell) and `e` (rejected); a, b and c together run without a shell.

| Population | a | b | c | a + b + c | d | e |
|---|---|---|---|---|---|---|
| Transcripts of agent sessions, weighted | 6.7 % | 8.6 % | 4.1 % | 19.4 % | 43.8 % | 36.8 % |
| Transcripts of agent sessions, distinct commands | 6.9 % | 9.4 % | 1.5 % | 17.8 % | 39.6 % | 42.5 % |
| Eight sources of agent commands, weighted | 36.9 % | 3.1 % | 20.9 % | 60.9 % | 14.9 % | 24.2 % |
| All sources, weighted | 25.7 % | 2.9 % | 27.6 % | 56.2 % | 21.0 % | 22.7 % |

The measure of this directory differs in three points: it reads the committed corpus only, it classifies the statements that depend on the current directory as `needs_base` instead of `run` or `rejected`, and it translates a single-line command with the working directory prefix described in `docs/conventions/shell-replacement-measures.md`. The values of the two measurements are therefore comparable in size, not equal.

The same measurement found that 34.8 % of the solution scripts of Terminal-Bench, 44.0 % of the GitHub Actions workflows for Linux and 0.2 % of the PowerShell scripts of GitHub repositories translate in whole.

The largest gaps of that measurement in the transcripts, weighted: pipe stages without a translation (`cut` 9.0 %, `head` 2.5 %, `grep` 1.7 %, `tail` 1.5 %, `sed` 1.0 %), here-documents 16.9 %, assignments `NAME=value` without a command 12.3 %, `$VAR` in a text 6.4 %, `cd` 4.9 %, `too_many_operands` 4.8 %, `source` 2.1 %, redirections 2.0 %.

## Corpus

The corpus was frozen on 2026-12-03.

| Part | Size |
|---|---|
| `agent-commands/transcripts.jsonl` | 46753 distinct commands, 89515 occurrences, all for bash |
| `agent-commands/tldr.jsonl` | 32570 distinct commands (31315 bash, 1057 cmd, 198 PowerShell) |
| `agent-commands/terminal-bench.jsonl` | 25 commands |
| `scripts/repository` | 37 scripts |
| `scripts/external` | 250 scripts: 233 solution scripts of Terminal-Bench and 17 installation scripts of 14 tools |
| `reference-tasks` | 36 tasks: 5 build, 8 files, 7 git, 5 processes, 2 test, 9 text |

The 36 Nurt solutions of the reference tasks were accepted by `nurt check -e` of the release 0.1.5 when the tasks were written.

## Reproduction

Build the program and the executable of the release 0.1.5, then run:

```text
cargo run -p nurt-bench --bin shell-replacement -- --corpus tests/corpus \
    --nurt PATH_TO_NURT_0.1.5 --jobs 8 --check-tasks \
    --text tests/corpus/BASELINE-0.1.5.report.txt --json tests/corpus/BASELINE-0.1.5.report.json
```

A second run with a different `--jobs` gives the same two files; the test `crates/nurt-bench/tests/shell_replacement.rs` checks this property with a stand-in for `nurt`.

## Measured values

The text report of the measurement is inserted here.
