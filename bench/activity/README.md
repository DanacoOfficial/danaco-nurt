<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/activity/README.md -->
<!-- Responsibility:   Documents the measurement of the actions of agents in the transcripts of sessions. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.9, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Actions of agents in the transcripts of sessions

`activity_map.py` counts what agents do in the transcripts of Danaco Code CLI (JSONL files, one per session): the calls of tools, the shape of every call of Nurt, the programs of the shell commands and the characters of the results. It writes only names and numbers, never the content of a command or of a result.

```sh
python3 -I bench/activity/activity_map.py --session 5f04dac1        # one session, by the prefix of its file
python3 -I bench/activity/activity_map.py                           # every transcript of the host
python3 -I bench/activity/activity_map.py --format json --minimum 2
```

## What it counts

| Part | Content |
|---|---|
| Calls by shape | `nurt command` (a program of Nurt that runs no program), `nurt run program` (a program run without a shell), `nurt run shell` (`run ["bash","-c", ...]`), `shell tool Bash` and `shell tool PowerShell`, and every other tool by name; each with the number of calls, the share and the characters of the results |
| Programs of the shell commands | For the calls that hold a shell command: the program of every segment of the command (split at `\|`, `\|\|`, `&&`, `;`, `&`, a new line, `$(` and a backtick; the text of a quoted string and of a heredoc is not read), the number of commands, the number of calls, the share of the shell calls and the characters of the results of those calls |
| Commands of Nurt | The statements and the stages of the programs of Nurt, outside the strings |
| Gaps | The programs that take at least `--minimum` percent of the shell calls, each with the command of Nurt that takes its place and the state `exists` or `gap` (`NURT_EQUIVALENT` in the script) |

A call that holds several programs counts once for each distinct program, so the shares of the programs add up to more than 100%. The characters of the results of such a call count for each of its programs.

## Results

| File | Content |
|---|---|
| `results/map-of-all-sessions.md` | The map of the actions of the agents in every transcript of the host (777 transcripts, 76739 calls of tools on 2026-12-10) and the list of the gaps of Nurt |
| `results/session-5f04dac1.md` | The reference measurement of the session of the release 0.1.10, before the changes of the topics 7 and 18; repeated on the same actions after them |

## Gaps

The table of the programs in `results/map-of-all-sessions.md` is the list of the gaps: for every program that takes at least 1% of the calls with a shell command it names the command of Nurt that takes its place. `exists` means that the command is in 0.1.9 and the agent does not choose it or needs a pipe of several programs; `gap` means that the replacement is missing: the programs that build and test (`cargo`, `bun`, `tsc`, `npm`, `go`, `pytest`, `gh`: `run` gives no summary of the result), the computation and the comparison in `python3` and `awk`, and the programs that the table does not map. The work of the topic 18 closes the gaps in this order of the share of the calls.

The tests: `cd bench/activity && python3 -B -m unittest test_activity_map`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
