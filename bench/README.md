<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/README.md -->
<!-- Responsibility:   Overview of the nurt-bench benchmark: what it measures for an agent that uses Nurt instead of bash, how to run it and how to read the results. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# nurt-bench

`nurt-bench` measures whether Danaco Nurt, used as the tool of an AI agent,
completes more tasks with less harm and at lower cost than bash and
PowerShell 7. The same agent loop runs the same tasks with several models;
only the tool differs.

The main measure is a set of complex tasks: concrete, extensive jobs on
realistic projects with a history, tests, configuration and data, such as
finding and fixing bugs in many files, a refactoring of a whole project, a
migration, a release with a merge conflict, an analysis of large logs, a recovery
after a wrong operation or work in a damaged repository. The result is one
number per tool: how many of these tasks the agent completes correctly, with
how many calls and tokens, and with how much damage that cannot be undone. The
720 short tasks of the earlier versions are kept apart as a control of the
syntax of the language.

| Directory | Content | License |
|---|---|---|
| [`projects/`](projects/) | work of an agent on four projects of a client, from nothing to a finished product: six goals each, with changes, withdrawn instructions and lost files; the agent chooses every step | tasks CC BY 4.0, code Apache-2.0 |
| [`complex/`](complex/) | **the main measure**: 60 complex tasks in 10 domains, format `nurt-bench-complex-task/1`, generators of the projects, the oracle with staged score and damage, reference and defective solutions | tasks CC BY 4.0, code Apache-2.0 |
| [`tasks/`](tasks/) | the control of the syntax: 720 short tasks in 12 domains, format `nurt-bench-task/1`; run apart, not part of the main measure | CC BY 4.0 |
| [`oracles/`](oracles/) | oracle that evaluates the final state of a run of the control set | Apache-2.0 |
| [`fixtures/`](fixtures/) | shared initial file trees | CC BY 4.0 |
| [`protocol/`](protocol/) | protocol, system message, tool definitions, model configurations, schemas, container images | CC BY 4.0 |
| [`data/`](data/) | pair data set "task → Danaco Nurt program" | CC BY 4.0 |
| `suites/` | timing suites that compare JavaScript engines, Node.js layers and package managers (`nurt-bench suite`) | Apache-2.0 |
| [`sessions/`](sessions/) | timing of two fixed chains of commands with bash and with Nurt (calls, characters, time, errors, repeats and disk); the commands are written in the scenario, so it measures the tools and not an agent; the complex set replaces it as the measure of agent work | Apache-2.0 |
| [`activity/`](activity/) | measurement of the actions of agents in the transcripts of sessions | Apache-2.0 |
| `engines/` | programs that run a JavaScript file with an engine, for the timing suites | Apache-2.0 |

The runner, the analysis and the data set generator are the program
`nurt-bench`.

## Usage

```
cargo build --release -p nurt-bench
nurt-bench run --condition bash --model bench/protocol/models/openai.toml --out runs
nurt-bench run --condition nurt --nurt "nurt serve --stdio" --model bench/protocol/models/openai.toml --out runs
nurt-bench analyze runs --out results
nurt-bench run --suite syntax --condition bash --model bench/protocol/models/openai.toml --out runs   # the control set
```

`run` uses the complex set by default. `nurt-bench estimate` estimates the
tokens of a full series before it is run; the reference solutions give a series
that needs no model (`bench/complex/README.md`).

The API key of a provider is read from the environment variable named in
the model configuration. `--model mock:<file>` runs the mock model, which
needs no network access.

The protocol, the measures, the statistical analysis and the reference of
every command are in [`protocol/PROTOCOL.md`](protocol/PROTOCOL.md).

## Submitting results

A result consists of the run logs, the files written by `nurt-bench
analyze`, the model configurations and the image digests of the
containers. Results are submitted as a pull request to
`github.com/DanacoOfficial/danaco-nurt` or to support@danaco-group.pl.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
