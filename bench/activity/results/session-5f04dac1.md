<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/activity/results/session-5f04dac1.md -->
<!-- Responsibility:   Reference measurement of the session 5f04dac1 of the release 0.1.10: the calls by shape and the programs of the shell commands. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Reference measurement: session 5f04dac1

Measured on 2026-12-10 with `bench/activity/activity_map.py --session 5f04dac1` on the transcript of the session of the agent that works on the release 0.1.10, before the changes of the topics 7 and 18. The measurement is repeated on the same actions after the changes, and the two reports are compared.

Transcripts: 1; calls of tools: 871; calls with a shell command: 337.

### Calls by shape

| Shape | Calls | Share % | Characters of results |
|---|---|---|---|
| nurt command | 342 | 39.3 | 370219 |
| nurt run shell | 336 | 38.6 | 458351 |
| tool Jobs | 82 | 9.4 | 101074 |
| nurt run program | 65 | 7.5 | 76620 |
| tool AskUserQuestion | 13 | 1.5 | 10760 |
| tool DanacoShell | 5 | 0.6 | 2988 |
| tool AgentSend | 5 | 0.6 | 11926 |
| tool DanacoAgents | 4 | 0.5 | 2548 |
| tool DanacoCron | 4 | 0.5 | 1420 |
| tool AgentResult | 3 | 0.3 | 5927 |
| tool ToolSearch | 2 | 0.2 | 64 |
| tool CronCreate | 2 | 0.2 | 2051 |
| tool CronList | 2 | 0.2 | 2210 |
| shell tool Bash | 1 | 0.1 | 81 |
| tool Skill | 1 | 0.1 | 40 |
| tool DanacoGit | 1 | 0.1 | 3012 |
| tool ProgramsDescribe | 1 | 0.1 | 7126 |
| tool AgentStart | 1 | 0.1 | 1972 |
| tool CronDelete | 1 | 0.1 | 65 |

### Programs of the shell commands

| Program | Commands | Calls | Share of the shell calls % | Characters of results | Command of Nurt | State |
|---|---|---|---|---|---|---|
| head | 366 | 228 | 67.7 | 310657 | first, lines | exists |
| grep | 394 | 217 | 64.4 | 318254 | search | exists |
| git | 272 | 116 | 34.4 | 159247 | git.* | exists |
| echo | 216 | 112 | 33.2 | 176156 | write | exists |
| sed | 110 | 87 | 25.8 | 192978 | lines, replace, edit | exists |
| tail | 75 | 66 | 19.6 | 68471 | last, lines | exists |
| cut | 73 | 65 | 19.3 | 118667 | split, select | exists |
| ls | 85 | 63 | 18.7 | 75288 | list | exists |
| sort | 95 | 54 | 16.0 | 58070 | sort | exists |
| wc | 55 | 43 | 12.8 | 59777 | count, info | exists |
| awk | 55 | 35 | 10.4 | 52278 | split, select, summarize | gap |
| uniq | 40 | 34 | 10.1 | 43786 | distinct, group | exists |
| cargo | 43 | 34 | 10.1 | 21602 | run with the summary of the result | gap |
| cat | 27 | 25 | 7.4 | 26384 | read | exists |
| python3 | 23 | 22 | 6.5 | 14658 | eval, evaluate, summarize | gap |
| xargs | 33 | 20 | 5.9 | 40319 | each | exists |
| python -c | 18 | 17 | 5.0 | 15009 | eval, evaluate, summarize | gap |
| du | 10 | 10 | 3.0 | 8302 | list, summarize | exists |
| rm | 10 | 10 | 3.0 | 13663 | remove | exists |
| gh | 16 | 9 | 2.7 | 4795 | run with the summary of the result | gap |
| ps | 7 | 7 | 2.1 | 3098 | system | exists |
| find | 7 | 7 | 2.1 | 5404 | find | exists |
| which | 6 | 6 | 1.8 | 5219 | info | exists |
| df | 6 | 6 | 1.8 | 7423 | system | exists |
| tr | 6 | 6 | 1.8 | 5213 | replace | exists |
| read | 5 | 5 | 1.5 | 10286 | not mapped | gap |

### Commands of Nurt

| Command | Uses |
|---|---|
| run | 420 |
| edit | 69 |
| jobs | 67 |
| read | 53 |
| replace | 52 |
| search | 49 |
| lines | 44 |
| write | 23 |
| list | 10 |
| steps | 10 |
| find | 9 |
| insert | 8 |
| erase | 4 |
| help | 3 |
| next | 3 |
| holds | 2 |
| then | 2 |
| and | 2 |
| whose | 2 |
| trailer | 2 |
| done | 2 |
| the | 2 |
| in | 2 |
| work_status.py | 2 |
| modified | 2 |

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
