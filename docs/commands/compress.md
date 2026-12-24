---
command: compress
group: archive
summary: Compress files individually with gzip, zstd, xz, bzip2 or lz4.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/compress.md -->
<!-- Responsibility:   Reference of the `compress` command: compress files individually with gzip, zstd, xz, bzip2 or lz4. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# compress

## Synopsis

```text
compress <path>... [name: value]...
```

## Description

`compress` writes the compressed form of each file next to it. The name of the
output is the name of the file with the extension of the algorithm appended:
`.gz`, `.zst`, `.xz`, `.bz2` or `.lz4`. A name that already has the extension
is extended again, so `data.tar` becomes `data.tar.gz`.

Each file is a separate stream; to pack several files into one archive use
`archive.create`. Content is streamed into a staged file of the transaction,
so memory use does not depend on the size of the file. zstd and lz4 streams carry a checksum of the content.

With `keep: false` the sources are removed in the same transaction, after
every output has been written. A failure leaves the sources in place.

An output that exists fails with `E_EXISTS` before anything is changed; the
command never overwrites a file. In the stage form, records of directories
and other entries that are not regular files are skipped. A path given twice
is compressed once.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `list<path>` | none | Files to compress in the source form. |
| `format` | `enum(gzip\|zstd\|xz\|bzip2\|lz4)` | `gzip` | Compression format; algorithm is accepted as its synonym. |
| `keep` | `bool` | `true` | Keep the original files. |
| `level` | `int` | none | Compression level of the algorithm. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none`, `entry` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `builtin` |

Notable entries: `nothing_matched` for an empty input.

## Examples

Compress a log file with gzip and keep it.

```nurt example
compress "/srv/app/app.log"
```

```text expected
OK compress · 1 file · created 1 · undo 41
  /srv/app/app.log.gz  create  0 → 3.1kib  914de846
```

Compress two files with zstd at level 19 and remove the originals.

```nurt example
compress "/srv/app/a.csv" "/srv/app/b.csv" format: zstd level: 19 keep: false
```

```text expected
OK compress · 4 files · created 2 · deleted 2 · undo 42
  /srv/app/a.csv.zst  create  0 → 6.0kib  1c2d3e4f
  /srv/app/b.csv.zst  create  0 → 9.3kib  5a6b7c8d
  /srv/app/a.csv  delete  41.2kib → 0  9e8d7c6b
  /srv/app/b.csv  delete  63.8kib → 0  0a1b2c3d
```

Compress the old logs of a directory with xz.

```nurt example
find "/srv/app/logs" glob: "*.log" type: file |> compress format: xz
```

```text expected
OK compress · 1 file · created 1 · undo 43
  /srv/app/logs/2026-01.log.xz  create  0 → 12.4kib  4e5f6a7b
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | The source form has no `path`. | Give the files to compress or pass `entry` records. |
| `E_PARAM_CONFLICT` | `path` is given in the stage form. | Remove `path`, or start the pipeline with `compress`. |
| `E_UNKNOWN_VALUE` | `format` names no supported format. | Use one of `gzip`, `zstd`, `xz`, `bzip2`, `lz4`. |
| `E_INVALID_VALUE` | `level` is outside the range of the algorithm (`problem: level_out_of_range`), or a path of the source form is not a regular file (`problem: not_a_file`). | Use a level of the range in the table; compress the files of a directory with `find ... type: file \|> compress`. |
| `E_EXISTS` | The output file exists (`problem: output_exists`). | Remove or rename the existing file. |
| `E_NOT_FOUND` | A file does not exist. | Check the path. |
| `E_STALE` | A source changed after the plan. | Repeat the call. |
| `E_PERMISSION` | A file cannot be read or the output cannot be written. | Check the permissions and the free space. |
| `E_IO` | A file cannot be read or the output cannot be written. | Check the permissions and the free space. |
| `E_NO_SPACE` | A file cannot be read or the output cannot be written. | Check the permissions and the free space. |
| `E_CANCELLED` | The call was cancelled or reached its time limit. | Repeat the call with a longer `timeout`. |
| `E_TIMEOUT` | The call was cancelled or reached its time limit. | Repeat the call with a longer `timeout`. |

## Related

`decompress` reverses the command. `archive.create` packs several files into
one archive. `read ... decompress: auto` reads a compressed file without
writing the decompressed form.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
