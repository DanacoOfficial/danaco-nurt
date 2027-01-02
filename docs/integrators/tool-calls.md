<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/integrators/tool-calls.md -->
<!-- Responsibility:   Documents Tool calls. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Tool calls

## Arguments and request

A tool call is turned into a request by placing `program`, `ast`, `cursor`, `accept` and `params` at the top level and every other argument in `options`. `params` is an object with the values of the parameters of a program that starts with `params { … }`, by name: typed JSON, or text that the declared type reads, as the command line passes it. The values are checked against the declaration before any effect, and a missing value without a default or a value of the wrong type is a language error:

<!-- schema: arguments -->
```json
{"program": "find \"/home/user/app\" glob: \"**/*.go\" |> count", "limit": 20}
```

<!-- schema: request -->
```json
{"nurt": "1.0", "program": "find \"/home/user/app\" glob: \"**/*.go\" |> count", "options": {"limit": 20}}
```

An unknown argument is a call error: the host returns it to the model as a tool error naming the argument. A request with two inputs, a relative `base` or a `limit` out of range is answered with the language error `E_ARG` in the report, with a fix.

## Result

The host returns `rendered.text` of the response to the model; for `format: "json"`, where `rendered` is absent for a program of one pipeline, it returns the report as JSON; for a program of several pipelines `rendered.text` is the JSON document with `report` and `reports`. A report with `error` (`report.error`) is returned as a tool error (`is_error: true` for Anthropic, an error response for MCP), so that the model reads `fix` and corrects the call. Language errors never raise exceptions in the bindings; `raise_on_error` changes this per call.

## Corrections and `accept`

The console corrects common mistakes of notation before binding. A correction that touches a target of a change is not applied; the report carries `E_AMBIGUOUS` with ranked candidates. This holds for a misspelt name of a command that changes the file system or a remote state or runs a program: `remvoe "/home/user/app/build"` does not run, and the first candidate is `remove "/home/user/app/build"`. A misspelt name of a command that only reads (`fnid`) is corrected and the program runs. The same holds for a text with an unknown escape that a place reads as a regular expression or a Windows path (`"\d+"`, `"C:\temp\new"`): a reading program runs with the correction shown, a changing program is offered as a candidate.

<!-- schema: response -->
```json
{
  "nurt": "1.0",
  "report": {
    "nurt": "1.0",
    "status": "failed",
    "kind": "remove",
    "error": {
      "code": "E_AMBIGUOUS",
      "message": "the target of the change is ambiguous",
      "candidates": [
        {"rank": 1, "ref": "c1", "program": "remove \"/home/user/app/build\"", "why": "the directory is named by the program"},
        {"rank": 2, "ref": "c2", "program": "remove \"/home/user/app/build/*\"", "why": "the contents of the directory only"}
      ]
    }
  }
}
```

The model, or the host on behalf of the user, accepts one candidate with a call that has only `accept`:

<!-- schema: arguments -->
```json
{"accept": "c1"}
```

The candidate runs exactly as listed. A candidate that expired or is unknown gives `E_EXPIRED_CANDIDATE`; the program is sent again. A host that asks the user for confirmation shows `program` and `why` of each candidate.

## Pages

A result longer than `limit` records ends with `report.next_cursor`. The next page is read with a call that has only `cursor` (and optionally `limit`):

<!-- schema: arguments -->
```json
{"cursor": "p-7f3a-2", "limit": 100}
```

Reading a page never runs a changing program again. A host that collects all pages calls `page` (`nurt serve`) or repeats the call until `next_cursor` is absent. `max_chars` limits the length of single text fields; `save_to` writes the full result to a file instead of the response.

## Size of a response

A host gets the text of a response whole, in one call, while it fits in the budget `output.budget_chars` (4000 characters by default; the call parameter `budget_chars` overrides it). The engine cuts every longer text, the output of a `run` and the report of a change included, unless the call gave `max_chars` or `save_to`; a cut text ends with `[shown N of M lines, n of m chars · full: <file> · next]` (one file with the full text and one call `next`; a host does not cut the text again) and the report carries `continuation`. The host sends the program `next` only when `continuation` is present and `remaining` is not `0`; a response without it is complete, and a host that calls `next` after it gets `E_CONTINUATION_EXPIRED`. A call without `limit` gets up to 75 records or changes whole, instead of a page of 50 and a second call for the rest; a call with `limit` gets exactly that many. The servers `nurt serve` and `nurt mcp` pass the rendered text on without dividing it, so a host that wants larger parts sets `output.budget_chars` in `[output]` of the configuration file or gives `budget_chars` in the call.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
