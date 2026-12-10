<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/activity/README.md -->
<!-- Responsibility:   Documents the measurement of the actions of agents in the transcripts of sessions. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Actions of agents in the transcripts of sessions

`activity_map.py` counts what agents do in the transcripts of Danaco Code CLI (JSONL files, one per session): the calls of tools, the shape of every call of Nurt, the programs of the shell commands and the characters of the results. It writes only names and numbers, never the content of a command or of a result.

```sh
python3 -I bench/activity/activity_map.py --root DIR --session 5f04dac1   # one session, by the prefix of its file
python3 -I bench/activity/activity_map.py --root DIR                     # every transcript below DIR (a glob is allowed)
python3 -I bench/activity/activity_map.py --root DIR --format json --minimum 2
```

## What it counts

| Part | Content |
|---|---|
| Calls by shape | `nurt command` (a program of Nurt that runs no program), `nurt run program` (a program run without a shell), `nurt run shell` (`run ["bash","-c", ...]`), `shell tool Bash` and `shell tool PowerShell`, and every other tool by name; each with the number of calls, the share and the characters of the results |
| Programs of the shell commands | For the calls that hold a shell command: the program of every segment of the command (split at `\|`, `\|\|`, `&&`, `;`, `&`, a new line, `$(` and a backtick; the text of a quoted string and of a heredoc is not read), the number of commands, the number of calls, the share of the shell calls and the characters of the results of those calls |
| Commands of Nurt | The statements and the stages of the programs of Nurt, outside the strings |
| Gaps | The programs that take at least `--minimum` percent of the shell calls, each with the command of Nurt that takes its place and the state `exists` or `gap` (`NURT_EQUIVALENT` in the script) |

A call that holds several programs counts once for each distinct program, so the shares of the programs add up to more than 100%. The characters of the results of such a call count for each of its programs.

## Runs of the benchmark tasks by agents of the host

The host holds no key of a provider of a model, so the tasks of [`../tasks/`](../tasks/) run with a background agent of Danaco and the model of the session, in two tool profiles: `bash` and `nurt-<version>`. `agent_runs.py` prepares the runs and collects their measures from the transcripts:

```sh
python3 -I bench/activity/agent_runs.py prepare --out runs --profiles bash,nurt-0.1.5,nurt-0.1.6,nurt-0.1.7,nurt-0.1.10 --per-domain 3
python3 -I bench/activity/agent_runs.py collect --out runs
```

`prepare` takes the first tasks of every domain (public, platform linux; the held-out tasks of `holdout.json` list only identifiers and hashes, so they cannot be read) and writes, for every profile and task, `runs/<profile>/<task>/spec.json` (the prompt with the system message of the protocol, the tool of the profile, the limits and the expected result) and `runs/<profile>/<task>/root/` (the initial file tree). Whoever starts the agents gives each its prompt and its tool, writes the identifier of the session in `session.txt` and the verdict of the oracle of [`../oracles/`](../oracles/) in `verdict.txt` (`pass` or `fail`). `collect` reads the transcripts of those sessions and prints, for every profile, the number of runs, the completed ones and the mean calls, characters of the results, errors and shell calls. The tests are in `bench/activity/test_agent_runs.py`. The release 0.1.10 holds no results of these runs.

## Gaps of Nurt

`activity_gaps.py` reads the same transcripts and lists the gaps: the activities that agents do with `bash -c`, the tools Bash and PowerShell and the programs that `run [...]` starts, each with the calls, the characters of the results and the command of Nurt that takes it over. It counts the programs of a shell command and those that `run` starts without a shell (the table gives both), the shapes of the pipelines (only names of known programs, every other name is `other`), the activities that the decision of the topic 18 names (an edit in place and a rename over a list of files with `sed` or `perl`, a build or a test whose output is cut by a pipe, a comparison of the literals of a text before and after a change, `awk`, `sleep`, `jq`), what the scripts of python do (by the words that they hold) and the subcommands of git. It writes no command, path, address or result.

```sh
python3 -I bench/activity/activity_gaps.py --root '/danaco-nexus/danaco-cache/accounts/*/code-cli/*/projects'
python3 -I bench/activity/activity_gaps.py --document --date YYYY-MM-DD --root '...' > bench/activity/results/gaps-of-nurt.md
```

`--document` writes the whole document that is kept in `results/gaps-of-nurt.md`. The tests are in `bench/activity/test_activity_gaps.py`.

## Results

| File | Content |
|---|---|
| `results/gaps-of-nurt.md` | The list of the gaps of Nurt with the command of Nurt that takes each over, the programs of `run`, the pipelines, and the causes that Danaco Official named on 2026-12-10 (item 18.1) |
| `results/map-of-all-sessions.md` | The map of the actions of the agents in every transcript of the host (777 transcripts, 76739 calls of tools on 2026-12-10) and the list of the gaps of Nurt |
| `results/session-5f04dac1.md` | The reference measurement of the session of the release 0.1.10, before the changes of the topics 7 and 18; repeated on the same actions after them |

## Gaps

The table of the programs in `results/map-of-all-sessions.md` (the state of 0.1.10) and the list in `results/gaps-of-nurt.md` (the state after the item 18.3) are the list of the gaps: for every program that takes at least 1% of the calls with a shell command it names the command of Nurt that takes its place. `exists` means that the command is in 0.1.10 and the agent does not choose it or needs a pipe of several programs; `gap` means that the replacement is missing: in 0.1.10 the programs that build and test (`cargo`, `bun`, `tsc`, `npm`, `go`, `pytest`, `gh`: `run` gives no summary of the result), and in both states the computation and the comparison in `python3` and `awk`, and the programs that the table does not map. After the item 18.3 `run` summarises the output of `cargo`, `go`, `npm`, `pytest`, `tsc`, `eslint`, `ruff`, `mypy`, `make`, `gcc`, `clang` and `git`; `bun` and `gh` stay gaps. The work of the topic 18 closes the gaps in this order of the share of the calls.

The tests of the map are in `bench/activity/test_activity_map.py`: `cd bench/activity && python3 -B -m unittest test_activity_map test_agent_runs`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
