<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bindings/python/README.md -->
<!-- Responsibility:   Package page of the Python binding of Danaco Nurt: installation and use of the client. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# nurt

Danaco Nurt is a command shell and language where every change can be undone. This package is the Python binding.

## Installation

```sh
pip install nurt
```

Platform wheels contain the `nurt` executable for Linux (glibc and musl), macOS
and Windows on x86-64 and ARM64. The library backend needs `libnurt` from the
archive `nurt-lib` of the release, named by `NURT_LIBRARY`. The source
distribution contains no binaries; it uses the files named by `NURT_LIBRARY`
and `NURT_EXECUTABLE`, or `nurt` found on `PATH`.

The package installs the console script `nurt`, which runs the bundled
executable:

```sh
pipx run nurt --version
```

## Usage

```python
from nurt import Nurt

with Nurt() as nurt:
    response = nurt.run('find "/home/user/project" glob: "**/*.py"', limit=20)
    if response.ok:
        print(response.text)
    else:
        print(response.error["code"], response.error.get("fix"))
```

`Nurt(backend=...)` selects how the engine runs:

| Backend | Engine |
|---|---|
| `"library"` | `libnurt` in the calling process, through `ctypes` |
| `"process"` | a child process `nurt serve --stdio` |
| `"auto"` (default) | `library` when the library is present and compatible, otherwise `process` |

Language errors are returned in the response (`response.ok` is `False`);
`raise_on_error=True` raises `NurtLanguageError` instead. Failures of the call
itself raise `NurtError`, whose `status` is the name of the `nurt_status` code.
Both backends report the language error of `check`, `parse` and `correct` the
same way: the result is the response `nurt-response/1` of the server, with the
status `failed` and the error in `report.error`, and `ParseResult.error` and
`CheckResult.error` read it from there. `catalog`, `history` and `space` raise
`NurtLanguageError` for such an error.
`Nurt.start` returns an `Execution` with events, timeout and cancellation; a
cancelled execution returns its response with the error `E_CANCELLED`.
`AsyncNurt` provides the same methods as coroutines.

## Documentation

https://nurt.danaco-group.pl

## License

This library is licensed under the Apache License 2.0; see `LICENSE` and
`NOTICE`. The program Danaco Nurt and the library `libnurt`, which it uses, are
licensed separately under the Danaco Nurt License 1.0 and are free of charge.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
