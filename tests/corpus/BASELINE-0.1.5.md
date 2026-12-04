# Baseline of the shell replacement measures: Danaco Nurt 0.1.5

This file records the values of M1, M2 and M3 for the release 0.1.5, the reference point of the release 0.1.6. The measures are defined in `docs/conventions/shell-replacement-measures.md`.

## Status

The values are not recorded yet. The measure starts one process of `nurt` for each command and script of the corpus, and the order of Danaco Official of 2026-12-03 forbids running programs during the build of the release 0.1.6. The full check of the release 0.1.6 runs the measure once, before the merge to `main`, with the executable of the release 0.1.5, and replaces the section "Measured values" with its text report.

## Reference measurement of the global corpus

Before the program `shell-replacement` existed, the release 0.1.5 was measured on a larger corpus of public sources (SWE-agent, SWE-smith, OpenHands and OpenThoughts trajectories, Terminal-Bench, NL2Bash, tldr-pages, GitHub Actions workflows, PowerShell repositories and `scripts` of npm packages). The measurement translated a sample of 65808 distinct units with `nurt migrate` and the method `correct` of `nurt serve`, weighted the units back to the full corpus, and ran nothing of it. Its classes are `a` (native), `b` (native with a stated assumption), `c` (`run` of an external program without a shell), `d` (only through a shell) and `e` (rejected); a, b and c together run without a shell.

The values of that measurement are not repeated here: they were weighted with private agent commands that are not part of the repository, so nobody can reproduce them from it.

The measure of this directory differs in three points: it reads the committed corpus only, it classifies the statements that depend on the current directory as `needs_base` instead of `run` or `rejected`, and it translates a single-line command with the working directory prefix described in `docs/conventions/shell-replacement-measures.md`. The values of the two measurements are therefore comparable in size, not equal.

The same measurement found that 34.8 % of the solution scripts of Terminal-Bench, 44.0 % of the GitHub Actions workflows for Linux and 0.2 % of the PowerShell scripts of GitHub repositories translate in whole.

## Corpus

The corpus was frozen on 2026-12-03.

| Part | Size |
|---|---|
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
