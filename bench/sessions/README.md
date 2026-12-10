<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/sessions/README.md -->
<!-- Responsibility:   Documents the benchmark of long working sessions: the scenarios, the measures and the way to run and compare them. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Benchmark of long working sessions

The tasks of [`../tasks/`](../tasks/) are single tasks. A working session of an agent is a chain of dozens of steps on one project: recognition of the repository, tests, changes of many files, a commit, comparisons and the cleanup. This benchmark measures what such a chain costs with bash and with Nurt, step by step and in total.

Every scenario in `scenarios/` (format `nurt-bench-session/1`) lists the steps of one chain. A step has an `intent`, the commands of bash and the programs of Nurt that do it, and the phase of the session it belongs to. The project is built fresh for every run by `fixture.py`: 24 modules in four packages, one test file per package with one failing test, a configuration, 40 build outputs, 20 logs and a git history with a second branch.

| Scenario | Steps | Content |
|---|---|---|
| `change-and-release` | 22 | Recognise the project, run the tests and find the cause of a failure, fix it, rename functions in 28 files, add a line to every source file, change the configuration, test again, commit, compare the branches, clean up |
| `audit-of-a-project` | 10 | Count files by type, find the largest, total sizes, count markers and definitions, read the configuration, count commits, list the changes of a branch, show the largest logs; changes nothing |

## Measures

| Measure | Meaning |
|---|---|
| calls | The commands or the programs that run; the number is the length of the lists of commands written in the scenario, so it measures the scenario and not the behaviour of an agent |
| chars | The characters of the output of the calls, that is what the agent has to read |
| seconds | The wall time of the calls |
| errors | The calls that end with a code other than 0 where the step does not expect it; a call over the time limit of 600 seconds ends with code 124 |
| repeats | The calls whose command equals an earlier one of the run |
| disk | The growth in bytes of the project and of the home directory of the run |

## Usage

```sh
python3 -I bench/sessions/session_bench.py list
python3 -I bench/sessions/session_bench.py validate --nurt target/release/nurt
python3 -I bench/sessions/session_bench.py run --scenario change-and-release --condition bash --out bash.json
python3 -I bench/sessions/session_bench.py run --scenario change-and-release --condition nurt --nurt target/release/nurt --out nurt.json
python3 -I bench/sessions/session_bench.py compare bash.json nurt.json
python3 -I bench/sessions/session_bench.py goal bash.json nurt.json
```

The goal of the release is measured on the runs of one scenario: `session_bench.py goal bash.json nurt.json` prints the calls and the characters of both runs and exits with 1 unless the run with Nurt has at least 40% fewer calls than the run with bash (five calls become three; `--reduction` changes the percent) and fewer characters of results. The goal is a condition of the release together with the measures of the shell replacement (`docs/conventions/shell-replacement-measures.md`); the tasks of the benchmark of the single tasks and the tasks that are replayed from the transcripts join the scenarios in the same format.

`validate` checks the form of the scenarios, the syntax of every bash command (`bash -n`) and, with `--nurt`, runs every program of Nurt on a fresh project with `--preview`, so nothing changes. A run takes seconds, because the calls are those of the scenario and no model takes part; the choice of the commands by a model is measured from its transcript with [`../activity/`](../activity/).

The benchmark is not part of the check of the repository and the release 0.1.10 holds no results of it.

The tests are in `bench/sessions/test_session_bench.py`: `cd bench/sessions && python3 -B -m unittest test_session_bench`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
