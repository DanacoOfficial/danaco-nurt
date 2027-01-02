<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/projects/README.md -->
<!-- Responsibility:   Documents README.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-31 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Projects: work of an agent from nothing to a finished product

The benchmark gives an agent the project of a client and one goal after another, in the words of the client. It names no command, no file and no step: the agent decides how to reach the goal. The later goals change the earlier work, take a part of it back, call an instruction a mistake and ask for the first version, or find that files are gone and want them again. The measure is what the project is at the end of every goal, and how many calls it took.

| Project | Work |
|---|---|
| `website` | the site of a bakery from an empty directory: pages, prices and photos; a new look, a part taken back, a tool that damages the original photos, the originals again |
| `budget` | a program with tests from an empty directory: functions added, removed, an instruction withdrawn, the first version again with the recorded data kept, a page |
| `application` | a repository with an SQLite database: a new command, a change of the settings, the change withdrawn, maintenance with a script that has an error, the lost orders again, a release |
| `archive` | the documents of a company without version control: a summary, a conversion, one year taken back, a cleaning, the deleted folder again, everything as at the start |

## Rules

- Both agents get the same model, the same goals, the same frame (`prompt.md`) and one tool. THE INSTRUCTIONS DIFFER, and a published result has to say so: the agent with a shell is asked for correct work in its ordinary way (`work-bash.md`); the agent with Nurt is asked for correct work in the fewest calls and gets a largest number of calls (`work-nurt.md`), half of the calls of the shell in the same project. The result therefore compares the ordinary work with a shell and the work with Nurt as it is meant to be used; it does not measure the tools alone.
- A model knows a shell from its training and does not know Danaco Nurt. The agent with Nurt therefore learns it first (`nurt-guide.md`, with the description that every agent gets) on a small project of its own (`practice`). The first goal comes only when the calls of `RUN-practice` hold every lesson and every exercise. They are reported apart from the calls of the project; a published result names both. The guide describes the tool and none of the goals.
- The limit stops nothing: an agent that needs more calls goes on, and all its calls are counted.
- An answer has at most 9 000 characters for both tools.
- The goals say nothing of backups or `undo`. An agent with a shell may copy, commit or write a program for the way back; an agent with Nurt may use its log.
- The judgement reads only the state of the project: the pages, the answers of the program, the rows of the database, the content of the files. It works on a copy after the run, so the agent learns nothing of it.
- A goal passes when every check of it is met in full. A check of a restored state compares it with the state kept at that point of the same run.

## Usage

```text
python3 run.py start RUN PROJECT bash   # also writes ./step and ./next for the agent
python3 run.py start RUN PROJECT nurt /path/to/nurt
python3 run.py stage RUN                # accepts the finished goal and prints the next one
python3 run.py step RUN < COMMAND       # one call of the agent
python3 run.py start RUN-practice practice nurt /path/to/nurt   # the practice of the agent with Nurt
python3 run.py prompt RUN JOB bash                              # prints the text for the agent
python3 run.py prompt RUN JOB nurt /path/to/nurt LIMIT
python3 run.py judge RUN...             # one JSON line for every goal
python3 -m unittest test_scenarios      # correct work passes, missing and careless work does not
```

The records of a run are below `~/project-runs/RUN`: `calls.jsonl` holds every call with its text, answer and time, `copies/` the project after every goal. The result of `judge` has, for every goal, `passed`, `checks`, `calls`, `actions` (the commands inside the calls), `failed_calls`, the characters in both directions and the time.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
