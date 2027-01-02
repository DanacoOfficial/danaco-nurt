<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bindings/dotnet/README.md -->
<!-- Responsibility:   Documents Danaco.Nurt. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Danaco.Nurt

Danaco Nurt is a command shell and language where every change can be undone.
This package is the .NET client; it works through the `libnurt` library or the
`nurt` executable.

## Installation

```
dotnet add package Danaco.Nurt
```

The package targets .NET 8 and .NET Standard 2.0 and runs on Linux, macOS and Windows.
It holds no program: install Danaco Nurt first (https://nurt.danaco-group.pl), and the
client finds `nurt` on the `PATH`. The `Library` backend needs `libnurt` from the
archive `nurt-lib` of the release.
It has no dependencies on .NET 8; on .NET Standard 2.0 it depends on
`System.Text.Json`.

## Usage

```csharp
using Danaco.Nurt;

await using var nurt = new NurtClient();
NurtResponse response = await nurt.RunAsync(
    "find \"src\" glob: \"*.cs\"",
    new RunOptions { Base = "/home/user/project", Format = OutputFormat.Text });
Console.WriteLine(response.Ok
    ? response.Text
    : response.Error!.Code + ": " + response.Error.Message);
```

An error of the language, for example `E_SYNTAX`, is part of the response:
`NurtResponse.Ok` is `false` and `NurtResponse.Error` holds the code, the position and the
ways to fix it. `RunOptions.ThrowOnLanguageError` raises `NurtLanguageException`
instead. A failure of the call itself raises `NurtCallException`, whose `Status` is a
status of `nurt.h` (`StatusName` gives its name, for example `NURT_E_ARG`).

A long program is started with `StartAsync` and waited for, cancelled or followed
through its events:

```csharp
await using Execution execution = await nurt.StartAsync("test \"/home/user/project\"");
await foreach (NurtExecutionEvent item in execution.ReadEventsAsync())
{
    Console.WriteLine(item.Kind);
}

NurtResponse result = await execution.WaitAsync(TimeSpan.FromMinutes(5));
```

A `CancellationToken` passed to `RunAsync` cancels the execution in Danaco Nurt.
A `NurtClient` may be used from several threads at once.

## Backends

| `NurtClientOptions.Backend` | Mechanism |
|---|---|
| `Auto` (default) | `Library` when `libnurt` is found and implements interface version 1.x; otherwise `Process`. |
| `Library` | `libnurt` loaded into the process. |
| `Process` | Child process `nurt serve --stdio`; it is started again by the next call after it exits. |

The library is searched for in `NurtClientOptions.LibraryPath`, the variable
`NURT_LIBRARY` and the file of the package for the current platform; the
executable in `NurtClientOptions.ExecutablePath`, the variable `NURT_EXECUTABLE`, the
file of the package and the directories of `PATH`. When nothing is found,
`NurtCallException` with the status `Io` lists the checked locations.

## Building and testing

```
dotnet build Danaco.Nurt.sln -c Release
dotnet test Danaco.Nurt.sln -c Release
```

The tests of the process backend use a scripted server built with the tests.
Further tests run when the following variables are set:

| Variable | Value |
|---|---|
| `NURT_TEST_LIBRARY` | Path of a build of `libnurt`; enables the tests of the library backend and the binding cases on it. |
| `NURT_TEST_SERVE` | Path of an executable that implements `nurt serve --stdio`; enables the binding cases of `conformance/bindings` on the process backend. |
| `NURT_TEST_SERVE_ARGS` | Arguments of that executable, separated by spaces; default `serve --stdio`. |

## Documentation

https://nurt.danaco-group.pl

## License

This library is licensed under the Apache License 2.0; see the files `LICENSE`
and `NOTICE`. The program Danaco Nurt and the library `libnurt`, which it uses,
are licensed separately under the Danaco Nurt License 1.0 and are free of charge.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
