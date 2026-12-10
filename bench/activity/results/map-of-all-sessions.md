<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/activity/results/map-of-all-sessions.md -->
<!-- Responsibility:   Map of the actions of the agents in all transcripts of the host and the list of the gaps of Nurt. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.9, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Map of the actions of the agents

Measured on 2026-12-10 with `bench/activity/activity_map.py` on every transcript of Danaco Code CLI of the host (`/danaco-nexus/danaco-cache/accounts/*/code-cli/*/projects`). The table of the programs lists the programs that take at least 1% of the calls with a shell command, with the command of Nurt that takes the place of each; the state `gap` marks a program whose replacement is missing or gives no summary.

Transcripts: 777; calls of tools: 76754; calls with a shell command: 29209.

### Calls by shape

| Shape | Calls | Share % | Characters of results |
|---|---|---|---|
| shell tool Bash | 17071 | 22.2 | 31487304 |
| tool Read | 13599 | 17.7 | 47895328 |
| nurt run shell | 12136 | 15.8 | 8001324 |
| nurt command | 10285 | 13.4 | 11184414 |
| tool Jobs | 6652 | 8.7 | 5214887 |
| tool Edit | 6084 | 7.9 | 1520906 |
| nurt run program | 3262 | 4.2 | 2155025 |
| tool Write | 2630 | 3.4 | 588503 |
| tool SearchContent | 2504 | 3.3 | 7270211 |
| tool DanacoShell | 467 | 0.6 | 248262 |
| tool DanacoFiles | 330 | 0.4 | 160251 |
| tool ProgramsDescribe | 321 | 0.4 | 1823687 |
| tool StructuredOutput | 171 | 0.2 | 6897 |
| tool VmLinuxExec | 118 | 0.2 | 82014 |
| tool GitCommit | 102 | 0.1 | 26256 |
| tool VmWindowsExec | 84 | 0.1 | 22996 |
| tool SearchFile | 77 | 0.1 | 93468 |
| tool DanacoTasks | 65 | 0.1 | 37931 |
| tool DanacoGit | 56 | 0.1 | 57183 |
| tool AgentSend | 56 | 0.1 | 79510 |
| tool AskUserQuestion | 49 | 0.1 | 34419 |
| tool DanacoAgents | 47 | 0.1 | 45078 |
| tool VmLinuxUpload | 39 | 0.1 | 10925 |
| tool DanacoVmLinux | 38 | 0.0 | 17587 |
| tool Fetch | 36 | 0.0 | 75761 |
| tool TaskUpdate | 34 | 0.0 | 6412 |
| tool Workflow | 34 | 0.0 | 50110 |
| tool SearchWeb | 32 | 0.0 | 24715 |
| tool ToolSearch | 27 | 0.0 | 769 |
| tool AgentStart | 27 | 0.0 | 98590 |
| tool Skill | 22 | 0.0 | 1048 |
| tool ProgramsRun | 22 | 0.0 | 13505 |
| tool DanacoVmWindows | 21 | 0.0 | 9937 |
| tool VmLinuxStart | 21 | 0.0 | 6152 |
| tool TaskCreate | 17 | 0.0 | 7600 |
| tool AgentList | 17 | 0.0 | 17046 |
| tool SearchPrograms | 16 | 0.0 | 38242 |
| tool AgentStop | 16 | 0.0 | 14553 |
| tool DanacoWeb | 13 | 0.0 | 5732 |
| tool GitTest | 12 | 0.0 | 17572 |
| tool AgentResult | 11 | 0.0 | 31983 |
| tool VmWindowsUpload | 10 | 0.0 | 3145 |
| tool Monitor | 9 | 0.0 | 2763 |
| tool ReportFindings | 9 | 0.0 | 189 |
| tool ListAgents | 9 | 0.0 | 3040 |
| tool VmLinuxStatus | 8 | 0.0 | 10543 |
| tool TaskList | 7 | 0.0 | 14458 |
| tool TaskStop | 7 | 0.0 | 2997 |
| tool DanacoCron | 6 | 0.0 | 3584 |
| tool VmWindowsStart | 5 | 0.0 | 1169 |
| tool SendMessage | 5 | 0.0 | 706 |
| tool GitBranch | 4 | 0.0 | 422 |
| tool VmLinuxInfo | 4 | 0.0 | 5614 |
| tool VmLinuxStop | 4 | 0.0 | 360 |
| tool ExitPlanMode | 4 | 0.0 | 38935 |
| tool VmWindowsInfo | 3 | 0.0 | 2954 |
| tool VmWindowsGet | 3 | 0.0 | 603 |
| tool VmWindowsStop | 3 | 0.0 | 746 |
| tool DanacoDiagnostics | 3 | 0.0 | 3852 |
| shell tool PowerShell | 3 | 0.0 | 261 |
| tool DanacoWebsites | 2 | 0.0 | 2708 |
| tool DanacoTests | 2 | 0.0 | 2662 |
| tool CronCreate | 2 | 0.0 | 2051 |
| tool CronList | 2 | 0.0 | 2210 |
| tool DanacoCode | 2 | 0.0 | 10478 |
| tool DanacoDevops | 2 | 0.0 | 4492 |
| tool DanacoTestsBrowserApps | 1 | 0.0 | 4568 |
| tool CronDelete | 1 | 0.0 | 65 |
| tool VmWindowsStatus | 1 | 0.0 | 1097 |
| tool GitStatus | 1 | 0.0 | 86 |
| tool DanacoData | 1 | 0.0 | 2742 |
| tool DanacoDocuments | 1 | 0.0 | 2093 |
| tool DanacoSecurity | 1 | 0.0 | 1074 |
| tool DanacoOwn | 1 | 0.0 | 6384 |
| tool ProgramsCatalog | 1 | 0.0 | 6595 |
| tool DanacoLsp | 1 | 0.0 | 1227 |
| tool DanacoSession | 1 | 0.0 | 972 |
| tool EnterPlanMode | 1 | 0.0 | 581 |
| tool Agent | 1 | 0.0 | 107 |
| tool read | 1 | 0.0 | 68 |
| tool DanacoDiagnosticsDisksHardware | 1 | 0.0 | 6065 |

### Programs of the shell commands

| Program | Commands | Calls | Share of the shell calls % | Characters of results | Command of Nurt | State |
|---|---|---|---|---|---|---|
| grep | 26300 | 15510 | 53.1 | 22248646 | search | exists |
| head | 20070 | 14037 | 48.1 | 19803220 | first, lines | exists |
| cut | 13119 | 9636 | 33.0 | 15747709 | split, select | exists |
| tail | 9372 | 7626 | 26.1 | 5457734 | last, lines | exists |
| sed | 10012 | 6863 | 23.5 | 17426166 | lines, replace, edit | exists |
| git | 13870 | 6234 | 21.3 | 6872718 | git.* | exists |
| echo | 7886 | 5337 | 18.3 | 5059982 | write | exists |
| ls | 5662 | 4429 | 15.2 | 4790743 | list | exists |
| cat | 5170 | 4325 | 14.8 | 6618427 | read | exists |
| bun | 3948 | 3115 | 10.7 | 2394054 | run with the summary of the result | gap |
| wc | 2715 | 2412 | 8.3 | 2704455 | count, info | exists |
| date | 1678 | 1664 | 5.7 | 592852 | evaluate | exists |
| sleep | 1639 | 1605 | 5.5 | 521226 | retry, jobs wait | exists |
| python3 | 2073 | 1554 | 5.3 | 1167363 | eval, evaluate, summarize | gap |
| python (heredoc) | 1540 | 1527 | 5.2 | 1519913 | eval, evaluate, summarize | gap |
| sort | 1929 | 1290 | 4.4 | 1119610 | sort | exists |
| rm | 1085 | 1005 | 3.4 | 608481 | remove | exists |
| awk | 984 | 837 | 2.9 | 1103564 | split, select, summarize | gap |
| tr | 951 | 790 | 2.7 | 594578 | replace | exists |
| ps | 758 | 733 | 2.5 | 385528 | system | exists |
| uniq | 788 | 719 | 2.5 | 598078 | distinct, group | exists |
| mkdir | 680 | 618 | 2.1 | 465167 | create | exists |
| tsc | 523 | 516 | 1.8 | 189284 | run with the summary of the result | gap |
| find | 637 | 510 | 1.7 | 553502 | find | exists |
| bash | 534 | 485 | 1.7 | 241576 | run | exists |
| gh | 636 | 457 | 1.6 | 199433 | run with the summary of the result | gap |
| python -c | 413 | 392 | 1.3 | 590426 | eval, evaluate, summarize | gap |
| seq | 322 | 318 | 1.1 | 104079 | evaluate, range | exists |
| xargs | 347 | 306 | 1.0 | 315220 | each | exists |

### Commands of Nurt

| Command | Uses |
|---|---|
| run | 16052 |
| jobs | 3786 |
| read | 3299 |
| search | 790 |
| write | 771 |
| replace | 764 |
| list | 342 |
| find | 334 |
| if | 207 |
| lines | 153 |
| for | 144 |
| remove | 137 |
| print | 129 |
| edit | 107 |
| help | 82 |
| select | 81 |
| info | 66 |
| add | 61 |
| packages | 61 |
| steps | 58 |
| create | 53 |
| services | 52 |
| return | 46 |
| continue | 42 |
| first | 37 |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
