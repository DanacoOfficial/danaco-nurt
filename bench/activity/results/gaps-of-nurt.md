<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/activity/results/gaps-of-nurt.md -->
<!-- Responsibility:   List of the gaps of Nurt that the actions of agents show, each with the command of Nurt that takes it over. -->
<!-- Dependencies:     bench/activity/activity_gaps.py -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Gaps of Nurt in the actions of agents

Measured on 2026-12-10 with `bench/activity/activity_gaps.py` on every transcript of Danaco Code CLI of the build host (item 18.1 of the release 0.1.10). The transcripts are read only; the document holds names of known programs (any other name is `other`), categories and numbers, and no command, path, address or result.

A gap is an action that an agent does with `bash -c`, the tool Bash or PowerShell, or a program that `run [...]` starts, and that Nurt does with a command of its own or does not do yet. The state `exists` means that the command is there and the agent does not choose it or needs a pipe of several programs; `gap` means that the replacement is missing. The column `Closed by` names the item of the release 0.1.10 that takes the action over. The states are those after the item 18.3: `run` summarises the output of `cargo`, `go`, `npm`, `pytest`, `tsc`, `eslint`, `ruff`, `mypy`, `make` and `git`.

## Causes that Danaco Official named

| Cause | Measured | Command of Nurt |
|---|---|---|
| Renaming of several symbols at once, skipping literals and comments, is done with `sed -i` or `perl -pi` over a list of files | 209 calls | `code.rename` with a list of symbols (18.2) |
| The output of a build or a test is piped to `grep`, `tail` or `head`, so the agent starts `bash -c` | 2544 calls; 13486 calls of `run ["bash","-c",...]` in all | `run` with `show: summary`, `filter:` and `tail:` and no pipe of programs (18.3) |
| The literals of a text are compared before and after a change with `git diff` or `git show` piped to `grep` | 807 calls | comparison of the literals in one command (18.4) |

## Measurements

Transcripts: 1672; calls of tools: 88725; calls with an external program (a shell command or `run [...]`): 35185.

### Calls by shape

| Shape | Calls | Share % | Characters of results |
|---|---|---|---|
| shell tool Bash | 17092 | 19.3 | 31489018 |
| tool Read | 15366 | 17.3 | 53523212 |
| nurt command | 14248 | 16.1 | 17354558 |
| nurt run shell | 13486 | 15.2 | 10020416 |
| tool Jobs | 7635 | 8.6 | 6275175 |
| tool Edit | 6585 | 7.4 | 1656209 |
| nurt run program | 4606 | 5.2 | 3495062 |
| tool SearchContent | 3724 | 4.2 | 10389172 |
| tool Write | 2796 | 3.2 | 630179 |
| tool DanacoShell | 589 | 0.7 | 331874 |
| tool DanacoFiles | 452 | 0.5 | 217947 |
| tool ProgramsDescribe | 323 | 0.4 | 1837902 |

### List of the gaps

| Gap | Calls | Characters of results | Command of Nurt | Closed by |
|---|---|---|---|---|
| program bun | 3115 | 2394054 | run with the summary of the result | not a program of the list of 18.3: the format of its output is not read by `run` |
| program python3 | 2867 | 2357363 | eval, evaluate, summarize | 18.4 computations, tables and comparisons |
| program other | 2695 | 1694533 | not mapped | 18.2 a command or a parameter of Nurt |
| program python (heredoc) | 1591 | 1615528 | eval, evaluate, summarize | 18.4 computations, tables and comparisons |
| program gh | 1073 | 399552 | run with the summary of the result | not a program of the list of 18.3: the format of its output is not read by `run` |
| count or sum with awk | 896 | 1211672 | summarize, group, select | 18.4 computations, tables and comparisons |
| program awk | 894 | 1206905 | split, select, summarize | 18.4 computations, tables and comparisons |
| comparison of the literals of a text before and after a change | 807 | 1199209 | diff with the literals of the text (18.4) | 18.4 comparison of texts and of literals |
| program python -c | 438 | 661492 | eval, evaluate, summarize | 18.4 computations, tables and comparisons |
| rename over a list of files with sed or perl | 209 | 148762 | code.rename (several symbols at once, skipping literals and comments) | 18.2 `code.rename` of several symbols, skipping literals and comments |

### Programs

| Program | Calls through a shell | Calls through `run` | Share of the calls % | Characters of results | Command of Nurt | State | Closed by |
|---|---|---|---|---|---|---|---|
| grep | 16235 | 51 | 46.3 | 23531120 | search | exists |  |
| head | 14708 | 5 | 41.8 | 20864189 | first, lines | exists |  |
| cut | 9829 | 0 | 27.9 | 16170234 | split, select | exists |  |
| tail | 7926 | 15 | 22.6 | 5759903 | last, lines | exists |  |
| git | 6661 | 1244 | 22.5 | 8541689 | git.* | exists |  |
| sed | 7173 | 30 | 20.5 | 18296688 | lines, replace, edit | exists |  |
| echo | 5659 | 1 | 16.1 | 5481585 | write | exists |  |
| ls | 4592 | 9 | 13.1 | 5053211 | list | exists |  |
| cat | 4391 | 6 | 12.5 | 6718428 | read | exists |  |
| bun | 3115 | 0 | 8.9 | 2394054 | run with the summary of the result | gap | not a program of the list of 18.3: the format of its output is not read by `run` |
| python3 | 1712 | 1155 | 8.1 | 2357363 | eval, evaluate, summarize | gap | 18.4 computations, tables and comparisons |
| other | 2413 | 282 | 7.7 | 1694533 | not mapped | gap | 18.2 a command or a parameter of Nurt |
| wc | 2545 | 12 | 7.3 | 2918456 | count, info | exists |  |
| sleep | 1680 | 162 | 5.2 | 602324 | retry, jobs wait | exists |  |
| date | 1664 | 26 | 4.8 | 597441 | evaluate | exists |  |
| python (heredoc) | 1591 | 0 | 4.5 | 1615528 | eval, evaluate, summarize | gap | 18.4 computations, tables and comparisons |
| sort | 1371 | 0 | 3.9 | 1250813 | sort | exists |  |
| gh | 492 | 581 | 3.0 | 399552 | run with the summary of the result | gap | not a program of the list of 18.3: the format of its output is not read by `run` |
| rm | 1064 | 7 | 3.0 | 695175 | remove | exists |  |
| awk | 894 | 0 | 2.5 | 1206905 | split, select, summarize | gap | 18.4 computations, tables and comparisons |
| bash | 508 | 343 | 2.4 | 493571 | run | exists |  |
| tr | 817 | 0 | 2.3 | 638579 | replace | exists |  |
| ps | 747 | 16 | 2.2 | 417363 | system | exists |  |
| uniq | 750 | 0 | 2.1 | 645331 | distinct, group | exists |  |
| mkdir | 637 | 3 | 1.8 | 486553 | create | exists |  |
| cargo | 352 | 273 | 1.8 | 369264 | run with show: summary | exists |  |
| find | 538 | 2 | 1.5 | 584057 | find | exists |  |
| tsc | 516 | 2 | 1.5 | 194065 | run with show: summary | exists |  |
| python -c | 438 | 0 | 1.2 | 661492 | eval, evaluate, summarize | gap | 18.4 computations, tables and comparisons |

### Activities that need a pipe of programs or a script

| Activity | Calls | Characters of results | Command of Nurt | State |
|---|---|---|---|---|
| print a range of lines with sed -n | 5685 | 16882702 | lines, read lines: | exists |
| output of a build or a test cut by a pipe | 2544 | 1927431 | run with show: summary and filter: (no pipe of programs, no bash -c) | exists |
| poll or wait with sleep | 1681 | 545327 | retry, jobs wait | exists |
| comparison of two texts or of a file before and after | 1306 | 1412446 | diff | exists |
| write a file with echo, printf or a redirection | 1073 | 548276 | write, insert | exists |
| in-place edit with sed or perl | 1008 | 853073 | replace, edit | exists |
| count or sum with awk | 896 | 1211672 | summarize, group, select | gap |
| comparison of the literals of a text before and after a change | 807 | 1199209 | diff with the literals of the text (18.4) | gap |
| rename over a list of files with sed or perl | 209 | 148762 | code.rename (several symbols at once, skipping literals and comments) | gap |
| JSON with jq | 175 | 199865 | query, documents | exists |

### What scripts of python do

| Purpose | Calls | Characters of results |
|---|---|---|
| read or write a file | 2016 | 2260540 |
| replace in text | 1293 | 1210036 |
| JSON | 562 | 971265 |
| sums and statistics | 260 | 345853 |
| walk of files | 126 | 138477 |
| run a program | 82 | 82065 |
| time | 55 | 26621 |

### Pipelines of programs (the 20 most frequent)

| Pipeline | Calls | Characters of results |
|---|---|---|
| grep \| head | 5166 | 8818518 |
| git \| head | 1925 | 2480508 |
| sed \| cut | 1852 | 5847186 |
| tail \| cut | 1827 | 1047346 |
| grep \| cut | 1668 | 3454929 |
| ls \| head | 1601 | 1722429 |
| git \| tail | 1276 | 1132093 |
| grep \| cut \| head | 1011 | 2280899 |
| grep \| grep \| head | 786 | 1314653 |
| bun \| tail | 714 | 401265 |
| cat \| head | 639 | 1173660 |
| git \| grep | 615 | 566263 |
| git \| wc | 545 | 347715 |
| grep \| head \| cut | 467 | 616862 |
| python3 \| tail | 415 | 291075 |
| git \| grep \| head | 409 | 442629 |
| git \| cut | 351 | 335897 |
| other \| head | 322 | 242439 |
| cat \| tail | 320 | 404045 |
| ls \| grep | 305 | 204142 |

### Subcommands of git

| Subcommand | Calls | Characters of results | Command of Nurt |
|---|---|---|---|
| status | 2205 | 1911496 | git.status |
| log | 2131 | 2026951 | git.log |
| diff | 1629 | 2597519 | git.diff |
| add | 880 | 604661 | git.add |
| grep | 659 | 679556 | git.grep |
| commit | 614 | 393589 | git.commit |
| worktree | 540 | 592519 | git.worktree |
| show | 535 | 894256 | git.show |
| branch | 515 | 547740 | git.branch |
| ls-files | 427 | 362408 | git.ls-files |
| fetch | 315 | 208589 | git.fetch |
| merge | 188 | 162016 | git.merge |
| push | 185 | 71601 | git.push |
| checkout | 178 | 161862 | git.checkout |
| rev-parse | 137 | 81893 | git.rev-parse |
| config | 123 | 119220 | git.config |
| stash | 108 | 80429 | git.stash |
| rm | 64 | 66804 | git.rm |
| switch | 55 | 52657 | git.switch |
| init | 49 | 46473 | git.init |

## Regeneration

```sh
python3 -I bench/activity/activity_gaps.py --document --date YYYY-MM-DD --root '/danaco-nexus/danaco-cache/accounts/*/code-cli/*/projects' > bench/activity/results/gaps-of-nurt.md
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
