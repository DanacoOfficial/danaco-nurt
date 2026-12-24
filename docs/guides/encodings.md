---
name: encodings
description: Detecting, preserving and converting text encodings and line endings.
commands: [info, read, write, convert, find, filter, select]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/encodings.md -->
<!-- Responsibility:   Guide: detecting, preserving and converting text encodings and line endings. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# encodings

## Detection

Text files are read in the encoding that Nurt detects: a byte order mark, valid UTF-8 or a code page. The `entry` record of `info` and `find` has the fields `encoding`, `line_ending` and `binary`, so a set of files can be inspected before any change.

```nurt
find "/srv/app" glob: "**/*.txt" |> select path encoding line_ending
```

## Preservation

A change to a text file keeps its encoding, its line endings and its byte order mark. Output of commands is always UTF-8. `read` with `encoding` forces the encoding when the detection is wrong, and `write` with `encoding`, `line_ending` and `bom` sets them for a new file.

```nurt
read "/srv/legacy/readme.txt" encoding: "windows-1250"
write "/srv/app/notes.txt" "first\nsecond\n" mode: create line_ending: crlf bom: true
```

## Conversion

`convert` changes the encoding, the line endings or the byte order mark of files. A parameter that is not given leaves that property unchanged, and `line_ending: keep` states this explicitly. The conversion is recorded in the trash and can be undone.

```nurt
convert "/srv/legacy/readme.txt" encoding: "utf-8" line_ending: lf
find "/srv/app" glob: "**/*.txt" |> filter line_ending == "crlf" |> convert line_ending: lf
```

## Mixed content

A file that mixes line endings keeps each line ending unless `convert` is applied: lines that a change replaces take the line ending of the line they replace, the last new line the line ending of the last replaced line, so the line end after a replaced text stays as it was, and the difference in the report is made from the text that is written. The document commands (`set`, `remove`) keep the encoding of an INI, environment or delimited file in a single-byte code page as `replace` does.

## Invalid content

A byte sequence that is not valid in the encoding fails with `E_ENCODING` and the position of the first invalid byte. A file that has valid multi-byte UTF-8 sequences and also invalid bytes is detected as UTF-8 when its valid multi-byte characters are at least as many as its invalid sequences: `replace`, `edit`, `convert` and the other commands that change text refuse it with `E_ENCODING` and leave it untouched, so a file never ends up in two encodings. Repair the invalid bytes, or read the file with `encoding:` set to its actual encoding. Content without any valid multi-byte UTF-8 sequence, and content in which the invalid sequences outnumber the valid multi-byte characters, is detected as `windows-1250`, `ibm852`, `iso-8859-2` or `windows-1252`: two letters of a single-byte encoding can form a valid UTF-8 sequence by chance (the bytes `ca 8c` are two capital letters of `windows-1250`), and such a pair does not make the text UTF-8. A file that contains binary data is skipped by `search` and `replace` unless `binary: text` is given.

## Errors

`E_ENCODING` reports an invalid sequence or an unsupported encoding name. `E_BINARY` reports that a text command met binary content. `E_UNSUPPORTED` reports an encoding that Nurt does not convert.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
