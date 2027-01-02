<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/trash.md -->
<!-- Responsibility:   Documents Trash and file system contract. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Trash and file system contract

This document specifies the contract of the operation log (module
`nurt_contracts::log`) and of the file system interface (module
`nurt_contracts::fs`). The Rust documentation of both modules is normative for
signatures; this document is normative for the protocol, the guarantees and the
reference semantics of test implementations.

## 1. Principles

1. Coverage. Every change of files, provider values or repository state
   made by a command goes through a mutation transaction and is recorded in
   the trash. The only exceptions are listed in the coverage table
   (`tables/log-coverage.toml`, section 13) and are always reported with an
   explicit irreversible marker.
2. Order. The previous content of every target is preserved before
   anything is changed. At every instant of a crash the previous content exists
   in at least one place.
3. Space priority. Free space for the user has priority over the trash.
   The trash never causes a user operation to fail for lack of space,
   eligibility or limits: when admission declines to keep the previous
   content, the operation proceeds unpreserved and the target is marked
   irreversible. A failure of the trash itself while it moves a removed
   target into the trash (any error other than a cross-device rename, which
   falls back to a copy, and a lack of space for that copy) fails the
   operation with the target still in place; a removal never deletes data
   after the trash failed to keep it.
4. Explicitness. Missing coverage is always visible in the result. Results
   never state until when an operation can be undone.

## 2. Concepts

The term change is defined in the [glossary](glossary.md#change).

| Term | Meaning |
|---|---|
| Operation | One effect stage of one program; one number (`OpId`), one entry per account, one entry part per volume. |
| Target | One address changed by the operation: a file system entry or a provider key (`TargetPath`). A directory tree removed or created as a whole is one target. |
| Preserve mode | How the previous state of a target is kept (`PreserveMode`, section 5). |
| Entry state | Persistent state of an entry (`EntryState`, section 6). |
| Operation state | State shown to the language (`OpState`): `available`, `partial`, `expired`, `undone`. |

Operation numbers form one sequence per account, starting at 1. Reads and
previews do not consume numbers. Numbers are unique but not necessarily dense.

### 2.1 Command log and trash

The trash has two parts. The command log (`nurt.log`) holds the sequence of
operation numbers (`seq`), the index of the operations of the account
(`ops.jsonl`, one line per command) and the lock of the account
(`account.lock`). The trash (`nurt.trash`) is the trash directory of one
volume: it holds the entries with the previous content of every changed,
moved or removed target. Content enters the trash by renaming, which works
only within one file system, so every volume has a trash of its own; the
command log is one directory per account.

| Part | System directory (after `sudo nurt setup`) | Without the system directory |
|---|---|---|
| command log | `/var/lib/nurt.log/<uid>` (Linux), `/Library/Application Support/Nurt/nurt.log/<uid>` (macOS) | `.nurt/nurt.log` at the highest writable directory of the volume of the state directory |
| trash of the system volume | `/var/lib/nurt.trash/<uid>` (Linux), `/.nurt.trash/<uid>` (macOS) | `.nurt/nurt.trash` at the mount point when the account may write there, otherwise at the highest writable directory of the target on the volume |
| trash of another volume | `<mount>/.nurt.trash/<uid>` | as above |

`nurt setup`, run once by the administrator, creates the roots with the user
and group `0` and mode `0711` and the directory of the calling account
(`SUDO_UID`) with mode `0700`. The trash prefers a system directory as soon
as it exists and moves the entries of the directory used before into it, one
rename per entry and only while no transaction of that directory is open. The
registry of the account (`volumes.json`) records the earlier directory, so
that the directory a manifest or an index row names is translated to the
current one. The files `seq` and `ops.jsonl` move into the command log directory the
same way. The key `nurt-trash.dir_name` (default `.nurt`) names the directory that
holds `nurt.log` and `nurt.trash` without the system directories; Windows
always uses it.

The trash writes only directories of the user it writes as: the effective
user of the process, or the account whose trash a process of the
administrator keeps (`privilege: elevated`). A state directory or a trash
directory of another user is refused, so a process of the administrator
started with the state directory of an account never writes files of its own
into that trash. A file of an entry that the process may not read is a
damaged entry (`E_TRASH_CORRUPT`): the other entries stay usable.

The trash directory of a volume is shared by every account that works on the
volume. An entry and its tombstone record the account that made it (the state
directory of the account). `history`, `undo` and `redo` see only the entries of
the calling account; entries written before the account was recorded have no
such record and are seen by every account. Recovery completes an entry of
another account but leaves its index row, and its marker, to that account.

Accounts with separate state directories number their operations locally. The
exclusive creation of the marker `pending/<N>` decides who owns a number. A
transaction that loses that claim (the marker or an entry of the number
already exists) takes a new number and tries again, at most eight times, while
it has no part open yet; only then is the trash given up for the operation.
The previous content is then kept by the cascade of preservation paths
(another place on the volume, the state directory, another volume, the result,
a file next to the result, memory) and, when a file holds it, named by the
entry. Only when no path accepts it is the target marked irreversible with
`trash_error` or `no_space_for_copy`, and the `detail` of the marker carries
the complete alert: that the operation cannot be undone, why, and every path
that was tried.

## 3. Transaction protocol

The executor opens a transaction with `LogStore::begin`, passes it to the
effect stage as `&mut dyn MutationTx`, and commits or rolls it back after the
stage returns. The stage never commits.

1. Declare and preserve. The stage declares every target with
   `MutationTx::preserve`, in one call or in batches. For each target the
   trash chooses a preserve mode, consulting `Admission`; it assigns the
   operation number at the first call, writes the entry in the `prepared`
   state and preserves the previous state of all declared targets before
   returning. `preserve` is not allowed after the first change. In a call that
   declares at least 64 targets, the previous content of a small file (at most
   4096 bytes, a single name, no extended attributes, ACL or streams) is kept in
   the manifest of the entry instead of a block per file (store `copy`, section
   5); the manifest is written again, durably, before `preserve` returns.
2. Apply. The stage changes targets with `MutationTx::apply`. New content
   is written to a staged file in the directory of the target, either filled
   by the trash (`Mutation::WriteBytes`) or by the stage through the handle
   returned by `MutationTx::stage` (`Mutation::CommitStaged`), and switched in
   atomically. The metadata of the previous file is transferred by the trash.
   In a transaction with at least 64 targets the trash does not flush each
   new file and directory right after the change; it flushes all of them with
   one `FsWrite::sync_paths` call before any other kind of change and before
   the commit. This is safe because the previous state of every target is
   durable before its change and the entry is `prepared` until the commit: a
   crash before the flush is rolled back by recovery, which restores every
   target that does not hold the recorded previous state, whatever part of the
   new content reached the disk (section 4). Nothing is committed before the
   flush returned; a failed flush rolls the transaction back. When the volume
   of an existing regular file has no room for the staged file (`E_NO_SPACE`
   while the staged file is created or filled) and the new content does not
   make the file larger (`WriteBytes` and `CopyFrom` of at most the size of the
   file, `WriteAt` that ends inside the file, `SetLength` not above the size),
   the trash writes the content into the file itself, after the previous
   content was kept: by the copy in the entry, or, when that copy fails for lack
   of room, by the cascade of preservation paths. The entry records the target
   as written in place, so that a rollback and `undo` restore the content by
   writing it back. A change that makes the file larger, a `CommitStaged` and a
   change of a file that does not exist are not written in place: they fail with
   `E_NO_SPACE` and nothing is changed. The lack of room for the trash itself
   never fails an operation: not the copy of the previous content, not the move
   of the previous file or of a replaced destination into the entry, not the
   commit.
3. Expected state. `TargetSpec::expect` (`unchecked`, `absent`, an entity
   tag or a content hash) is checked atomically with the change. A mismatch
   fails with `E_STALE` and rolls the whole transaction back. An entity tag
   is `size-modified-volume-low-high` in hexadecimal, optionally followed by
   `-sha256:<digest>`; tags without the hash are accepted. The tag is opaque:
   its form depends on how it was made. File modification times have a
   granularity of up to 2 s (FAT) and, on ZFS and ext4 without multigrain
   timestamps, a few milliseconds, so a same-size rewrite within that
   granularity leaves size and time unchanged. A tag with a hash is therefore
   also compared with the hash of the current content. A read stage that read
   the content (`read`, `lines`, `edit`, `convert`, `compress`, notebooks) puts
   the hash of the bytes it returned into the tag, so an edit, convert or
   compress after such a read refuses a foreign same-size rewrite with
   `E_STALE`. Tags made from metadata only (`list`, `find`, `info`, the git
   apply, `write`/`copy`/`remove` of paths they did not read) are checked by
   metadata, as before; a same-size rewrite within the timestamp granularity is
   not detected for them. Clocks: the check relies on the local clock only in
   change tracking (see below); NFS attribute caches and a file system clock
   that differs from the local clock by more than 3 s are not covered.
4. External writers. Targets written by a library (embedded database
   engine, repository index writer) or by a launched program are declared with
   the action `external_write`; the trash preserves their full previous
   content by clone or copy. After the writer finishes, the stage reports the
   changes with `MutationTx::observe_external`. Declared external targets not
   reported are dropped from the entry at commit and their copies released.
   Changes detected by scanning without a declared target are recorded as
   irreversible (`previous_content_not_kept`) unless a copy exists. The
   directories that a program removed are recorded with
   `MutationTx::observe_removed_directories`: the entry keeps their permission
   bits, modification times and, when the scan read them, their owner, extended
   attributes and ACL, and undo and rollback make them again before
   the files that were in them.
   A directory
   declared with the action `create_tree` (`git.init`, `git.clone`) is
   populated by its own operation, so what lies in it when the operation is
   undone is not a change of another program: `undo` removes the tree without
   `on_conflict`, and still reports a conflict for a path that a later entry of
   the log changed inside it.
5. Effects outside the file system. Network requests, stopped processes,
   changed services and installed packages are recorded with
   `MutationTx::mark_irreversible`. A transaction may consist of markers only.
6. Exempt writes. Writes that are outside the trash by design and never
   undone (content-addressed objects added to a repository object store) are
   recorded with `MutationTx::record_exempt`.
7. Commit or roll back. `MutationTx::commit` makes the changes durable
   and the entry `committed`, and returns an `OpHandle` for the report. A
   transaction that changed nothing and marked nothing returns a handle with
   `op: null`, and no entry exists. `MutationTx::rollback` restores every
   target changed so far, in reverse order. Dropping a transaction without
   commit rolls it back.
8. Checks after the change. A stage may check the result before the
   executor commits (validation, diagnostics); on failure the executor rolls
   back with reason `validate_failed` and the result has status `rolled_back`.
   A check after commit (`verify`) uses `LogStore::rollback_committed`,
   which creates an entry of kind `undo` and marks the source entry undone
   with cause `verify_failed`. Failures detected before commit create no new
   entry.

After a method of `MutationTx` fails, the transaction is rolled back and every
further call fails with `E_ROLLED_BACK`. Misuse of the protocol (preserve after
a change, an undeclared target, a mutation that does not match the declared
action) is a defect of the caller: test builds panic, production builds fail
with `E_STAGE_FAILED` and roll back.

### 3.1 Common operations

| Operation | Declaration (`TargetAction`, `Expect`) | Mutation |
|---|---|---|
| Replace the content of a file | `modify`, entity tag of the read stage | `write_bytes`, or `stage` and `commit_staged` for streamed content |
| Create a file | `create`, `absent` | `write_bytes` or `commit_staged` |
| Append | `append` | `append_bytes` |
| Write at an offset, change the length | `modify` / `truncate` | `write_at` / `set_length` |
| Remove a file or a directory tree | `delete` | `remove` |
| Rename or move, also across volumes | `rename { to, replace }` | `rename` |
| Replace an entry by one of another kind | `replace` | `remove`, then a creating mutation |
| Create a directory or link | `create` / `link` | `create_dir`, `create_link`, `create_hard_link` |
| Change metadata | `attributes` | `set_meta` |
| Set or remove a provider value | `modify` / `delete` on a provider target | `provider_set` / `provider_remove` |
| Copy a provider key with its subtree, or a value | `create`, `absent`, on the destination | `provider_copy` from the source key |
| Undo a change of a provider target | `modify` on the changed target | `provider_restore` with the kept snapshot |
| Library writes the file itself | `external_write` | `observe_external` after the write |
| New tree populated by the operation | `create_tree` | writes inside are not declared |

Several files changed by one command are one transaction and one operation,
reported as a bulk operation and undone as a whole.

### 3.2 Command-level operations

`FileOp` pairs the declaration and the mutation of each row of the table
above (`write`, `create`, `append`, `write_at`, `set_length`, `remove`,
`rename`, `copy`, `copy_over`, `create_dir`, `create_link`,
`create_hard_link`, `set_meta`), with `expect` and `size_hint` as optional
settings. `apply_ops(tx, ops)` performs one protocol pass: it declares and
preserves every target with a single `preserve` call and then applies the
mutations in order. The previous entry of a target declared with `replace` is
removed before the mutation that creates the new one; a link at the path is
replaced itself, and the file it names stays as it is. A command therefore
never chooses a preserve mode, the order of the protocol or the strategy across
volumes; the trash does.

Streamed content and library writes keep the explicit form: declare all
targets with `preserve`, then `stage` and `commit_staged` per file, or
`observe_external` after the library wrote the file. Applying a mutation to
an undeclared target is a protocol violation (section 3).

`AfterState.meta`, when present, holds the metadata the trash read after
the change, so that callers recording file status (a repository index) do
not repeat the `stat`.

## 4. Crash guarantees and recovery

| Moment of the crash | State after recovery |
|---|---|
| Before the entry is `prepared` | Nothing changed; no entry. |
| After `prepared`, during preservation or apply | The entry is rolled back: targets whose current hash equals the hash before are left alone; targets with the hash after, or unknown, are restored from the preserved data; staged files are removed. The entry becomes `undone` with cause `crash`. |
| During rollback (`rolling_back`) | The rollback is completed; it is idempotent. |
| After `committed` | The entry is complete and can be undone. |
| During reclaim (`expiring`) | The removal of the entry data is completed. |
| Manifest fails its integrity check | The entry becomes `corrupt`; its data is kept for manual salvage. |
| The rollback cannot be made: the previous content of a target cannot be located, or the directory that held a target no longer exists | Nothing is changed; the entry becomes `corrupt`, and its data is kept for manual salvage. The entry is not tried again. |

The manifest of an operation with at least 256 targets has format version 2:
the target records are packed (`targets_z`: the JSON array compressed with
Zstandard, Base64), and the digest covers the unpacked manifest. The items of
an undo or redo entry are packed in the same way (`items_z`), so that the entry
of an undo of many files stays proportional to their number with a small
constant. A trash written before this format is read unchanged (version 1); a reader of version 1
rejects version 2 and changes nothing.

`LogStore::recover` runs before the first transaction of a process and
before the first operation after a reboot; it also expires overdue entries.
The expiry pass reads every entry of every trash volume, including the
entries of other accounts, so a host that starts often may set a review
interval (`LogBuilder::review_interval`; the program `nurt` sets 60
seconds). Within the interval after a review `recover` skips the expiry pass,
unless the boot changed, the account made an operation (the length of its
operation index changed) or the retention settings changed. `undo` and `redo`
run the expiry pass under the same rule before they read the entries, so an
entry that later operations put over the step limit is never undone within
the interval. The record of the
last review is the file `review-stamp.json` in the state directory. The space
service, `sweep`, `trash.limits`, `trash.pin` and `trash.purge` do not
consult the interval. The program `nurt` runs the pass of `recover` on a
thread of its own (`LogBuilder::review_in_background`), at most once per
interval also after operations of the account, so the trash works before the
pass ends; `undo` and `redo` of an entry then read only that entry for its step
and age limits. The file `review-attempt.json` in the state directory records
the beginning of such a pass, so one program per interval begins it. A program
that runs one command waits at most 2 seconds for the pass that it began, after
its result is written; the wait doubles, up to 128 seconds, for every pass in a
row that the end of a program cut off. An entry can therefore outlive its age limit by
at most the interval, and entries that other accounts add can exceed a size
budget for that time. The expiry pass reads the manifest of an entry of another account
but not its state file, because it expires only the entries of its own
account.
File systems without durable metadata after a flush have the trash disabled
by default.

## 5. Preserve modes

| Mode | Used for | Undo |
|---|---|---|
| `moved` | deletion; overwritten destination of a move | moves the entry back |
| `exchange` | overwrite by atomic exchange of names | moves the old content back |
| `replace_backup` | overwrite on Windows, backup name of the replace call | as `exchange` |
| `hardlink` | overwrite, hard link to the old content before replacement | as `exchange` |
| `clone` | block-sharing clone of the old content | writes the clone back |
| `copy` | byte copy of the old content, in a block of the entry or, for small files of an operation with many targets, in the manifest (`inline`, hex) | writes the copy back |
| `none` | previous content not kept; always with an irreversible marker | not possible |
| `created` | the target did not exist | moves the new entry into the undo entry |
| `meta` | metadata change only | restores the recorded metadata |
| `ref` | repository references and index, kept as files | restores the recorded files |
| `value` | provider value or key subtree | restores the snapshot, including absence |
| `append` | append, reference log; previous length and prefix hash | truncates |
| `rename` | rename within a volume | renames back |
| `external` | effect outside the file system; with an irreversible marker unless the entry keeps an inverse operation | runs the inverse operation, when there is one |

One entry may combine several modes for its targets (for example a hard
reset: `ref`, `append`, overwrite modes, `moved` and `created`). The undo check
covers every target of the entry, whatever its mode.

The default overwrite strategy is `exchange` with fallback to `clone`, `copy`
and `none`. A file with more than one hard link is written in place so that all
names see the new content; its previous content is kept by clone or copy and
the report shows `hardlink_set_preserved`.

## 6. Entry states

| Entry state | Operation state | Meaning |
|---|---|---|
| `prepared` | not listed | Being preserved or applied; rolled back after a crash. |
| `committed` | `available` | Can be undone. |
| `rolling_back` | not listed | Rollback in progress. |
| `partial` | `partial` | Some items released for space or undone individually; the rest can be undone. |
| `undone` | `undone` | Undone completely; cause `undo`, `rolled_back`, `crash`, `verify_failed` or `validate_failed`. |
| `expiring` | `expired` | Being reclaimed. |
| `expired` | `expired` | Only a tombstone remains for `history`. |
| `corrupt` | `expired` | Failed its integrity check, or could not be rolled back after a crash. |

## 7. Admission and space priority

Before preserving a target the trash asks `Admission`. Admission keeps the
previous content only when all hold: the volume is eligible
(`Admission::eligibility`), the space service is alive, free space after the
write stays at or above reserve plus margin, and the size budget holds.
Otherwise it releases the oldest entries within the synchronous time budget;
when that is not enough it returns `skip` with the reason reported to the user
(`trash_inactive`, `no_space_for_copy`, `too_large_for_trash`,
`network_volume`, `removable_volume`). Admission never fails.

| Volume state | Condition | Behaviour |
|---|---|---|
| `normal` | free space at or above the soft threshold | data accepted; expiry by limits only |
| `soft` | between reserve and soft threshold | data accepted only when free space after the write stays at or above reserve plus margin; background reclaim |
| `hard` | below the reserve | no data accepted; immediate reclaim |
| `emergency` | below half the reserve | as `hard`, reclaim on all cores, callers do not wait |

The trash is inactive by default on network, removable and memory-backed
volumes and on volumes without durable metadata; it is active on overlay
volumes, where entries of lower layers are preserved by copy.

An unreachable volume recorded in `volumes.json` (an unmounted share, a
stalled NFS or SMB server) never blocks the start. The space module asks every
recorded volume on a helper thread and waits for all answers no longer than
`space.volume_probe_ms` (default `1500`) in total. A volume that does not
answer in that time, or answers with an error, is skipped for the session with
one concise note, not an error; the other volumes work as usual. An operation
whose target lies on a skipped volume fails with `E_TIMEOUT` (no answer) or
`E_IO` (error), the problem `volume_unavailable` and a hint to mount the volume
or check the share. The volume stays in `volumes.json`; it is asked again at
the next start and after one minute. The start of the module itself is waited
for at most four times that limit; a start that takes longer is reported as a
problem of the trash and admission finds the service down until it ends.
Recovery and every other read of the trash directories of the account leave
out a skipped volume, so they do not wait for it. A program that changes a
path written in it that lies on a skipped volume fails before it runs with the
problem `volume_unavailable`; a path on an available volume is never refused
because of another volume. The skipped volumes are named once on the error
stream of the first call of a process (also with verbosity `quiet`) and by
`nurt doctor`.

## 8. Undo and redo

| Selector | Semantics | Entry |
|---|---|---|
| `last` | newest available entry of the session that is not an undo | `undo`, scope `op` |
| `op` | one entry, completely | scope `op` |
| `to { after, all_sessions }` | all available entries newer than `after`, newest first, as one transaction; other sessions skipped and reported unless `all_sessions` | scope `to` |
| `file { path, since }` | newest entries that touched one file, for that file only; source entries become `partial` | scope `file` |
| `to { after: 0, all_sessions: false }` | the whole session: the command `undo session: true`, and `undo since:` with a number or a mark, which gives `after` the number of the mark | scope `to` |
| `paths { op, paths }` | selected items of one entry; the entry becomes `partial` until all items are undone | scope `paths` |

The conflict check compares the current hash of every item with the hash
recorded after the operation (for preserved data, the hash before) for the
whole selection before the first write. A directory that the operation created
is compared by kind and permission bits; the entries inside it that no item of
the selection removes count as differences of the kind `created`, and a link
counts as changed when the length of its target differs. An entry below a
directory that a newer item of the selection renamed is compared at the address
it has now; an entry below a directory that a newer item removed is compared
when the directory is back. With `on_conflict: report` (default)
differences fail with `E_LOG_CONFLICT` and nothing changes; `force` undoes
anyway and keeps the current content in the undo entry, and in a text file that
changed after the operation it undoes only the changes of the operation (a
three-way merge of the content before, after and now; a later change of the
same lines, binary content or content after the operation that was not kept
fails with `E_LOG_CONFLICT`) and overwrites every other difference; `merge`
performs the same merge strictly: any difference that is no change of text
content (a removed or replaced entry, a later change of attributes, a later
rename) fails with `E_LOG_CONFLICT` with the reason `not_content_change` or
`later_entry_beyond_content`, and the outcome lists every merged file with
the hunks undone and kept; `restore` restores the whole file and removes
the later changes; `include_later` also
undoes later entries touching the same items; `partial` undoes the remaining
items of a partial entry; `abort` changes nothing. The undo is itself an entry
with its own number; it keeps the current state of every restored item, so it
can be redone. The content of a file is written back only over a regular file:
a directory or a link that took its place is moved into the entry of the undo
first. A later ordinary operation on the same items invalidates `redo`
through the conflict check.

The content after the operation, the common ancestor of the merge, is kept for
a change of the content of a text file, in any encoding that the merge reads,
by `modify`, `append` and `truncate`. A file of at most 64 KiB is kept in the
manifest (`after.content`, within 256 KiB per operation). A larger file of at
most 8 MiB is kept in the file `after.<index>.zst` of the entry directory,
compressed with Zstandard at level 3, within 32 MiB per operation; the
manifest records its bytes in `after.content_file`, and they count in the
bytes held by the entry. The merge uses the file only when the SHA-256 of its
content equals the hash recorded after the operation; a missing or damaged
file counts as content that was not kept. When the entry keeps no content
after the operation, the merge takes it from the newer entries of the same
file (at most 256, from the oldest): the content such an entry kept before or
after its own change, when its SHA-256 equals the recorded hash.

The merge decodes the three contents with one encoding: the byte order mark,
and without one the detection of the encoding (UTF-8, UTF-16, windows-1250,
iso-8859-2, windows-1252, ibm852). Content of ASCII characters only fits
every encoding without a byte order mark except UTF-16. Different encodings,
or a byte order mark in some of the contents only, fail with the reason
`encoding_mismatch`; an operation that changed only the line endings fails
with `eol_conflict`. The merged text is written in the encoding and with the
byte order mark of the file.

When several operations of the selection changed one file, their undo is
merged as a chain from the newest: the undo of the newest operation into the
content now, the undo of each older one into the result of the step before
it. The chain holds only when the content before each operation is the
content after the operation before it; a file that changed between two of
them fails with `several_operations`. Each step is written as one item of the
undo and checks the hash of the content that the step before it wrote.

`on_overlap` decides a merge (`merge` or `force`) whose later changes touch
the lines of the operation: `refuse` (default) fails with `E_LOG_CONFLICT`
and the reason `overlap`; `keep_later` leaves every hunk of the operation
that a later change touches as it is now and undoes the other hunks. Each
hunk left is listed in `skipped` of the merged file and counted in
`skipped_hunks`; when every hunk of the operation is touched the undo fails
with `overlap`. With another `on_conflict`, `on_overlap: keep_later` fails
with `E_INVALID_VALUE`.

`follow_rename: true` lets a merge follow a file that later logged
operations moved or renamed. The file is followed by its content, since an
atomic write replaces its inode: the chain starts at the path of the item and
the hash recorded after the operation, and reads the later available entries
from the oldest. A change of the content of the path (`modify`, `append`,
`truncate`) whose hash before equals the hash of the chain moves the hash to
the hash after it; a rename of the path whose hash before equals the hash of
the chain, or is not recorded, moves the path to the destination (up to 16
renames). Any other later change of the path ends the chain, and the undo
fails as without `follow_rename`. The merge reads and writes the file at the
path where the chain ends, the merged file records `followed` (`from`, `to`)
and the old path is not created again. With another `on_conflict`,
`follow_rename` fails with `E_INVALID_VALUE`.

`redo` takes `on_conflict: report` (default) or `merge`. A redo is the undo of
the undo entry, so `merge` applies the changes of the operation again inside
a text file that changed after the undo, with the content kept before the
undo, the content after it and the content now, under the rules of the merge
above; another value fails with `E_INVALID_VALUE`. When a redo with `report`
fails with differences that the merge resolves, the first program in `fix` is
`redo N on_conflict: merge`.

### 8.1 Elevated entries

An operation that runs with `privilege: elevated` is executed by a separate
process with the identity of the administrator. Its entries are in the trash
of the account that asked for it, like every other entry, and the account has
access to their copies. There is one trash and one counter: an elevated
entry takes the next number of the account, and `history`, `log.status`,
`undo`, `redo` and `pin` treat it like any other entry. The entry names the
backend in its `action` (`elevated:<backend>`), and the report of the
operation states `elevated: true` and the `backend`.

The elevated process writes the entry, with the previous content, owner,
group, mode, access control list, extended attributes and the security context
of every target (sections 3 to 7), with the rights of the account, not of the
administrator: on Linux it can switch the file system user and group of the
calling thread (`fsuid`, `fsgid`) to those of the account for every call that
concerns the state directory or a trash directory of the account, so the
kernel checks each component of the path, a link included, with the
permissions of the account, and every file and directory is created owned by
the account. On macOS and the other Unix systems, which have no `fsuid`, the
process opens the trash directory without following links (it must be a
directory owned by the account), creates every file with `openat(O_CREAT |
O_EXCL | O_NOFOLLOW)` and every directory with `mkdirat` relative to that
descriptor, and gives each new entry to the account with `fchown` (`fchownat`
with `AT_SYMLINK_NOFOLLOW` for a link) and `fchmod` before anything is
written; on Windows the backend `self` runs as the same account and needs
none of this. In every case the process never follows a link with more rights than the account has,
and it never leaves a file owned by the administrator below the state
directory. A copy of a target into the trash is read with the rights of the
administrator and written with those of the account, block by block; a hard
link, a clone or a rename of a target into the trash is not used (the trash
copies instead). The account sends the user, the group and the state directory
in the request (`nurt-elevated/1`); the elevated process refuses a state
directory that is not an existing directory owned by that user, and a user that
differs from the one the backend recorded (`SUDO_UID`). The request of an
operation with `as_user` carries no owner: the entry is in the trash of that
account.

`undo` and `redo` of an entry that an elevated operation wrote restore the
targets with the rights of the administrator, through the same backend with the
same access rule, and report `elevation_reason: elevated_entry`; without a
backend they end with `E_PRIVILEGE` and `next_steps`. `undo` and `redo` without
a number first find the entry they would restore, as the trash does (the
newest available entry that is not an undo, or the newest available undo, of
the session); when an elevated operation wrote that entry, they end with
`E_PRIVILEGE` and the next step `undo N privilege: elevated` (`redo N …` for
`redo`), with the number of the entry. `undo to:` runs with the rights of the
account.

An `enable` or `disable` is undone only when the recorded start type is
`disabled` or `automatic` (release 0.1.1). A service whose recorded start type
is `manual`, `static` or `masked`, or a delayed start on Windows, makes the
entry irreversible: the report keeps the marker `service_changed` and its
`detail` gives the reason. A package that the repository no longer offers in
the recorded version is irreversible per package; the other packages of an
`upgrade` stay undoable.

Operations outside the file system are undone by inverse operations. The report of
`undo` and of `redo` lists the changes of all inverse operations of the entry. When
one of them fails, those before it are taken back, and an `undo` that waits for an
approval leaves the entry available. The operations and their inverses are:

| Operation | Recorded state | Undo |
|---|---|---|
| `package.install` | whether the package was installed before and its version | `package.remove` when it was not installed before; reinstall of the recorded version when the install changed the version |
| `package.remove` | installed version | `package.install` of that version when the repository still offers it; otherwise irreversible at the time of the change |
| `package.upgrade` | versions before the upgrade | install of the recorded versions when the repository still offers them; otherwise irreversible per package |
| `start`, `stop` (services) | previous state | the opposite command |
| `enable`, `disable` | previous start type | the opposite command with the recorded start type |
| `restart`, `stop` of a process | none | irreversible; the report states `irreversible` before the change |
| `run`, `http.request` | the program given as `inverse`, checked before the change | that program; without `inverse` irreversible |
| `db.sql` | the rows of every changed table and their SHA-256 before and after, below `db-undo/<id>` of the state directory | `db.restore` of the copy while the tables hold the rows that the change left |
| `db.restore` | the same for the rows that it replaces | `db.restore` of that copy |
| `container` with `start`, `stop`, `run` | the state before | the opposite action; the removal of the container that `run` created |
| `container` with `remove` | the `inspect` and the writable layer of a container, an archive of a volume, a `save` of an image, below `container-undo/<id>` of the state directory | `container action: restore` of the copy, when no object has that name |
| `git.push` over HTTP and SSH | the object that the remote reference named before and after | a push of the earlier object with a lease on the later one; it needs `approve: true` |
| `firewall.allow`, `firewall.deny` | target `firewall:<rule>`, `absent` to `present` | `firewall.remove` of the rule, in the backend and table that were used |
| `firewall.remove` | target `firewall:<rule>`, `present` to `absent`, one change per removed rule | `firewall.allow` or `firewall.deny` of every removed rule |
| `network.route_add`, `network.route_remove` | target `route:<destination>` with `via=<gateway> dev=<interface> metric=<n>` | the opposite command with the recorded route |
| `network.dns_set` | target `dns:<interface>` with `servers=<list>;search=<list>` | `network.dns_set` with the previous servers and domains; `/etc/resolv.conf` is a file target restored from the trash |
| `clock.timezone_set`, `clock.ntp` | targets `clock:timezone` and `clock:ntp` | the same command with the previous value |
| `clock.set` | target `clock:time` | irreversible; the report keeps the marker `external_effect` and its `detail` gives the reason |
| `windows.cim` with `invoke` | target `cim:<class>.<method>` with the namespace and the condition | the documented opposite method on the same instances; otherwise irreversible |
| `accounts.create` | absent before; the state after is read from the system and holds `home_made` when the creation made the home directory | `accounts.remove`; with `keep_home: true` unless `home_made` is recorded |
| `accounts.modify` | shell, home, groups, comment and lock state before and after | `accounts.modify` with the recorded values of the fields that changed |
| `accounts.remove` | the whole state of the account; the home directory goes through the trash | `accounts.create` with the recorded identifier, shell, home, groups and comment, and `accounts.modify` for a locked account; the trash restores the home directory |
| `accounts.password` | none | irreversible |
| `groups.create`, `groups.remove` | absent before; identifier and members | pairwise; a removed group returns with `groups.add_member` of its members |
| `groups.add_member`, `groups.remove_member` | members before and after | the opposite command |
| `mount`, `unmount` | absent before; device, type and options | pairwise; an edit of `/etc/fstab` is a file of the trash |
| `sysctl.set` | previous value | `sysctl.set` with that value; the file of `persistent: true` is a file of the trash |
| `modules.load`, `modules.unload` | loaded or not | the opposite command |
| `power.restart`, `power.shutdown` | schedule | `power.cancel` for a scheduled action; irreversible when the action runs at once |
| `power.cancel`, `disks.partition`, `disks.format` | none | irreversible; the preview of a disk change lists the data that is lost |

Files changed by a program started with `run` and `privilege: elevated` are not
preserved; the entry is irreversible and the report says so.

## 9. Errors

All methods of `MutationTx` and `LogStore` return the language error. The
details of trash errors carry the types of the trash module:

| Code | When | Details |
|---|---|---|
| `E_STALE` | expected state does not match | `path`, `expected`, `actual` |
| `E_NOT_FOUND`, `E_EXISTS`, `E_PERMISSION`, `E_PRIVILEGE`, `E_IN_USE`, `E_NO_SPACE`, `E_IO` | failure of a target | `path`, `kind` (file system error kind), `os_error`, `holders` |
| `E_CANCELLED` | the operation was cancelled; rolled back | none |
| `E_ROLLED_BACK` | call on a transaction that was rolled back; failed check after the change | `reason` |
| `E_ROLLBACK_FAILED` | rollback or undo could not restore every item | `failed`: list of `TargetPath` |
| `E_STAGE_FAILED` | protocol misuse in production builds | `problem` |
| `E_LOG_NOOP` | no such entry, nothing to undo or redo | `op`, `state` |
| `E_TRASH_EXPIRED` | an entry of the selection expired; nothing changed | `expired`: list of `OpId` |
| `E_LOG_CONFLICT` | the undo check found differences; nothing changed | `conflicts`: list of `Conflict` |
| `E_LOG_PARTIAL` | a partial entry and the call asked for the whole entry | `op`, `available`, `unavailable` |
| `E_TRASH_CORRUPT` | the entry failed its integrity check | `op` |

Lack of space for the trash, an inactive trash and trash input/output
errors are never errors of a user operation.

A start of the trash that fails is not final. A request that comes at least 5
seconds after the last attempt starts it again, and the changes after a
successful start keep their previous content. Until then the entry of the list
`irreversible` with the reason `trash_inactive` or `trash_error` names the error
of the start in `detail`, `E_APPROVAL_REQUIRED` names it in the detail
`trash_problem`, `log.status` in the field `problem`, and `journal-audit.jsonl`
of the state directory records every new error once, with the event
`trash.start_failed`.

## 10. Retention

An entry expires when any of three limits is exceeded (steps, age, size) or
when the user needs the space. Limits are evaluated against the current
configuration: lowering a limit expires entries immediately, raising it never
restores expired entries. Expiry removes the content of an entry also below
directories whose mode denies the account to write or to read (`0555`, `0000`).
An entry that cannot be removed, because it holds a directory of another
account, is left for a later pass, does not keep the other entries from expiring
and is recorded in `journal-audit.jsonl` with the event `trash.unremovable`.
A removal that the end of a program cut off is completed by the next expiry pass,
before anything else expires. A bulk operation expires as a whole; only reclaim for
space may release part of an entry, which then becomes `partial`.

The step limit and the age limit do not expire the newest entries of a session
that has not ended, as many as `nurt-log.session_max_ops` names (default 500);
its older entries expire by the limits. A session has ended when the newest entry of the session is older
than `nurt-log.session_idle` (measured as the age of an entry is, by the wall
clock that never moves backwards, so that suspension and power-off count and a
wall clock moved backwards never keeps a session open; default 4 hours, `0s`
ends a session at once). Entries without a session, which the command line
makes, count together as one session of the account. The
size budget, the budget over all volumes and the need for free space apply to
every entry, so the rule that free space for the user has priority and that the
trash never refuses an operation is unchanged: content released for space
makes the entry `partial` and the alert is the same.

The size budget of a volume (`nurt-trash.max_size`) is by default 10% of its
capacity, at least 2 GiB and at most 50 GiB. The expiry pass holds it for the
whole trash of the volume and expires the oldest entries of the account first,
entries of a session that has not ended included. An operation of at
most 1% of the budget is admitted without reading the entries, so the time of a
small change does not grow with the trash; the trash may exceed the budget until
the next review, which begins at most once a minute. A larger operation
makes room before it starts.

The account of an entry is recognised by the state directory itself, not by the
text of its path. An entry of a state directory that no longer exists belongs to
no account; one day after its commit every account on the volume may expire it,
and its own limits then decide.

### 10.1 Sessions: marks, changes and the preview of an undo

A mark (`session.mark`) names a point of the trash of a session: it stores
the number of the newest entry of the account when it was set. Marks take no
number and are no entries; they are kept per session in the state directory
(`session-marks/<hash>.json`, version 1, removed after `session.ttl` without a
change) and are read with `LogStore::session_marks`.

`LogStore::session_changes` computes, from the entries of one session, the
net change of every file: the state before the oldest entry that touched the
file (its preserved content when kept) against the state found now. A file
changed back is not listed; a moved file is listed once with its source; a file
whose current state differs from the one the last entry of the session left is
marked `external`. It lists by path, counts entries by number and never by
time.

`LogStore::session_reasons` reads the recorded program of each entry of a
session and returns what it states: the `label` and `description` of `run` and
the message of `git.commit`. Nothing is inferred. `session.summary` composes its
text from the net changes, the marks and these reasons; the command is in the
group `trash` of the catalog and is implemented by the crate `nurt-code`,
because the comparison of symbols is a service of that crate.

`LogStore::undo_preview` selects entries exactly as `undo` does and returns
what the undo would do without writing: the items with the state they return
to, the items that cannot be restored (released for space, never kept), the
differences of the undo check as a list instead of an error, the skipped
entries of other sessions and the expired entries of the range. It consumes no
number.

Retention state (number of entries, bytes held, oldest entry, effective limits
and their sources) is reported only by `log.status`
(`LogStore::status`). `OpHandle`, `UndoOutcome` and every other result
carry no expiry time and no quantity from which one can be derived. The one
exception is `OperationRecord`, the record of `history`: its field `expires`
is the earliest time at which the age limit expires an available entry, and
its field `expired_by` names the reason why an expired entry expired (`ops`,
`time`, `size`, `space` or `purge`, the reason of its tombstone; `irreversible`
for an available entry that left nothing to restore and carries reasons of
irreversibility, which `history` lists as expired). `E_TRASH_EXPIRED`
carries the same reasons in its detail `reasons`.

An operation that releases entries of earlier operations to make room for its
own (the size budget of the volume, the need for free space) names them in an
irreversible marker `trash_entries_expired` of its own report, with their
numbers in the `detail` of the marker.

An operation that the trash could not keep is stopped before it runs and needs
the approval of the call (`E_APPROVAL_REQUIRED`) when the trash can forecast it
(`LogStore::forecast`): its previous content exceeds `nurt-trash.max_op_size`
or the size budget with `nurt-trash.oversize = skip`, the log is disabled, or
its volume holds no trash and no other volume can take the content. The plan
of the stopped operation and the irreversible marker of each target are shown
as for a preview.

## 11. File system interface

`Fs` is the read-only interface given to every command. `FsWrite` performs
mutations; each method requires a `TxScope`, which only trash and space
implementations create, so commands change data only through `MutationTx`.
`Provider` and `ProviderWrite` serve path-like resources such as `registry:`
and `env:`; writable providers support snapshots and exact restoration.

Paths are absolute and lexically normalised (`AbsPath`); their serialized form
is the language form with `/` separators. A path with bytes that are not valid
Unicode is serialized as the object `{"path": <language form with U+FFFD>,
"raw_path": <native bytes, base64>}`, and is read back from `raw_path`, so the
manifest of an entry leads back to the entry that was changed; the directory
listing of a preserved tree gives such a name as `raw_path` next to `path`.
Errors are `FsError` values with a
kind that maps to a language code:

| Kind | Code |
|---|---|
| `not_found` | `E_NOT_FOUND` |
| `permission_denied`, `read_only` | `E_PERMISSION` |
| `privilege` | `E_PRIVILEGE` |
| `exists` | `E_EXISTS` |
| `in_use` | `E_IN_USE` |
| `no_space`, `quota_exceeded` | `E_NO_SPACE` |
| `stale` | `E_STALE` |
| `cross_device`, `unsupported`, `invalid_path`, `not_a_directory`, `is_a_directory`, `not_empty`, `name_too_long`, `loop`, `interrupted`, `io` | `E_IO`, with the kind in the details |

## 12. Reference semantics for test implementations

Test implementations must behave exactly as follows, so that tests written
against them hold for the real implementations.

### 12.1 Pass-through trash (`NoopLog`)

1. `begin` returns a transaction that applies mutations directly to the
   underlying `FsWrite` with a scope of purpose `operation`.
2. `preserve` validates the declarations as the real trash does (existence
   for `create`, `modify`, `delete`; the expected state) and returns, for every
   target, mode `none` with reason `trash_inactive`.
3. Operation numbers are assigned from 1 upwards per instance, at the first
   `preserve` or, for marker-only transactions, at commit.
4. `apply` checks the expected state immediately before the change and fails
   with `E_STALE` on mismatch; after any failure every further call fails with
   `E_ROLLED_BACK`.
5. `commit` returns a handle with all targets marked `trash_inactive`;
   `rollback` restores nothing and lists every changed target in `failed`.
6. `history` returns an empty list; `details`, `undo`, `redo` and
   `rollback_committed` fail with `E_LOG_NOOP`; `pin` reports every entry
   as not available; `purge`, `status` and `space` return empty results;
   `limits` returns `applied: false`; `recover` and `sweep` return empty
   reports.
7. A recording variant additionally keeps the list of calls in order, for
   assertions that every mutation went through a transaction.

### 12.2 Admission

The test admission returns `eligible`, `keep`, state `normal` and `alive`,
unless configured otherwise; a configured decision applies to every request.

### 12.3 Virtual file system

1. Paths are compared byte-wise on case-sensitive volumes; on volumes
   configured as case-insensitive, after NFC normalisation and case folding.
2. Each failure condition yields one error kind: missing entry or parent
   `not_found`; a file used as a directory component `not_a_directory`; an
   existing destination with `no_replace` or `create_new` `exists`; removal of
   a non-empty directory `not_empty`; a rename between volumes `cross_device`;
   `exchange`, `replace_with_backup` and `clone_file` on a volume without the
   feature `unsupported`; a configured sharing violation `in_use` with the
   configured holders.
3. `read_dir` returns entries in byte order of their names.
4. Timestamps are taken from the injected `Clock`; every content change sets
   the modification time to the current wall time and increments nothing else.
5. File identities are assigned from 1 upwards per volume; a rename keeps the
   identity, a new file gets a new one.
6. The entity tag is `(size, modified_ns, file_id)`; `content_hash` is
   SHA-256 of the content.
7. `holders` is empty unless configured; `can_write_dir` follows the mode bits
   of the directory for the configured account.
8. Faults are injected per path and operation (`permission_denied`, `io`,
   `no_space`, `in_use`, `loop`, short reads) and apply to the next matching
   call only, unless configured as persistent.

## 13. Coverage table

`tables/log-coverage.toml` (format `nurt-coverage/1`) is the source
of the coverage table. It has one row per command, or per command and action,
of the categories change and run, and of trash commands with an effect.

| Field | Meaning |
|---|---|
| `command` | catalog command name |
| `action` | optional action, mode or target variant; a row without it covers the whole command |
| `group` | catalog group |
| `changes` | what the operation changes |
| `preserve` | preserve modes (section 5) |
| `coverage` | `full`, `partial`, `none` or `no_effect` |
| `irreversible` | reasons reported for the row, in addition to `generic_irreversible` |
| `exception` | description of the exception; required for `partial` and `none` |
| `note` | optional clarification |

Rules of the coverage values: `full` rows list only modes that keep data and no
reasons; `partial` rows list at least one mode that keeps data and an
exception; `none` rows list `none` or `external` (possibly with modes for local
side effects) and an exception; `no_effect` rows list no modes.

The reasons listed in `generic_irreversible` may degrade any row (inactive
trash, network or removable volume, no space for the copy, size limits, a
failure of the trash while recording). The
test suite checks that the table is well formed, that every catalog command and
every catalog action with an effect has a row, that every row names a catalog
command, and that irreversible catalog entries are not marked `full` and
reversible ones are not marked `none`.

The coverage test of the trash implementation runs every row: it performs
the operation, compares the full tree state (hashes and metadata) before the
operation and after undo, checks the preserve mode against the table, checks
the irreversible reasons of `partial` and `none` rows, and detects mutations
outside a transaction.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
