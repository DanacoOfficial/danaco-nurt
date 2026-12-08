---
title: Effect report
order: 6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/effect-report.md -->
<!-- Responsibility:   Documents Effect report. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.8, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Effect report

Each run returns a description of the effect, not only the fact that something ran. The format is `nurt-report/1`; the schema and the complete field list are in the [specification](../../spec/report.md).

## Status

| Status | Meaning |
|---|---|
| `ok` | the program ran and the effect was applied |
| `planned` | a preview computed the targets and the effect; nothing changed |
| `partial` | the effect was applied to part of the targets; `irreversible` or `error` lists the rest |
| `failed` | the program failed; the member `error` describes it |

## Fields

| Field | Content |
|---|---|
| `op` | number of the trash entry of the operation; absent for reading programs and previews |
| `targets` | number of files, directories and bytes that the program touched |
| `changes` | changed targets on the current page |
| `notable` | unusual effects such as `mass_delete`, `size_shrunk` or `nothing_matched` |
| `irreversible` | effects that undo cannot reverse |
| `records` | result of a reading program: record type, number of matches and rows |
| `error` | code, message, stage, position and corrections of a failed program |

## Verbosity and paging

The call parameter `verbosity` selects `quiet`, `normal` or `detailed`. `limit` sets the number of records or changes on a page and `cursor` reads the next page; reading a page again never runs a changing program again. A response that leaves lines, records or the end of long lines out carries the field `continuation` and the first line of its text ends with `more: next`; the command `next` returns the next part (`next 200`, `next all`, `next full`). `format` selects `text`, `json`, `markdown` or `compact`.

## Operations on many targets

An operation with 200 or more targets is a bulk operation. The description shows the extensions, the first and last targets and the unusual effects, and the full list is available through the cursor.

## Large changes need approval

A program that reads only returns its result. A change that stays below the thresholds is applied and reported. Changes that together reach `scope.approve_targets` targets (default 5000) or `scope.approve_bytes` bytes (default `10gib`) in one program or script are not applied: the effect that brings the sum to a threshold is stopped, and the report has the status `planned`, lists its planned changes as a preview does, and carries the error `E_APPROVAL_REQUIRED` with the problem `approval_required`. That effect changes nothing and the trash gets no entry for it. Repeat the same program with the call option `approve: true` (command line `--approve`) to apply it; `erase` is not subject to this check and asks for its own confirmation with `E_CONFIRM`.

The size is not the only reason for an approval. Nurt keeps a free zone: the project (the `base` of the call, the directory of the `.nurt.toml`, the `scope.project_roots` of the user), the directories of `scope.free_dirs` and the temporary directory of the host. Inside it a program runs without approval below the thresholds. A write, a removal or a move outside it (a system directory, the home directory outside the project, another volume), a command that the catalog gives an external or an irreversible effect (`git.push`, `trash.purge`, `package.install`) and an operation with `privilege: elevated` need the approval whatever their size. So does a connection of `http.request` or `http.download` to a local address (loopback, private, link-local or unique local), judged by the address the client connects to, after name resolution and on every redirect (reason `local address`). The error `E_APPROVAL_REQUIRED` gives the zone and the reason in one line, for example `needs approval (zone: approval): external effect; irreversible effect; the change cannot be undone`, says `the change cannot be undone` and states `irreversible: true` in the details when the effect is irreversible (an external effect that `undo` can reverse, such as `start`, does not), and its `fix` repeats the same program. A `run` of a program that removes or overwrites a path that the call cannot record (a system directory, a tree of more than 2000 entries outside `watch`) is announced as irreversible in the plan and needs the approval too. `scope.zones = false` leaves only the thresholds; a project file cannot change `scope.zones` or `scope.free_dirs`.

The error says how to repeat the program with an approval: set the environment variable `NURT_APPROVE` to `1` for the call. `0` for either threshold turns that check off, and the thresholds are not keys of a project file, so a project cannot lower them. A call with `preview: true` is never stopped.

The count includes the files and directories below a removed directory when the change reports them, and the size of a target is the larger of its size before and after. The check covers the changes that the trash records; it does not cover actions that `undo` cannot revert.

## Protected paths

Some paths are never removed, moved or overwritten as a whole, whatever the approval. The commands `remove`, `erase`, `move`, `rename` and `copy` refuse them in the plan with `E_INVALID_VALUE`; the `problem` names the check, `found` and `details.path` hold the path, and nothing changes. `approve: true` and `privilege: elevated` do not lift the refusal, and the error has no `fix`, because no program that repeats the target is accepted. A shell command that removes or moves such a path (`rm -rf /`, `rm -rf /*`, `rm -rf ~`, `rm -rf $HOME`, `rm -rf /etc`, `sudo rm -rf /`) is not translated and ends with the same error.

| `problem` | Protected path |
|---|---|
| `root` | The root of a file system: `/`, and the root of every drive on Windows. |
| `home` | The home directory of the account and every parent of it; the home directory of any account (`/root`, `/home/NAME`, `/Users/NAME`, `C:\Users\NAME`). |
| `system_path` | A system directory and, for the directories that only hold other directories, its direct children. Unix: `/bin /boot /dev /etc /lib /lib32 /lib64 /libx32 /opt /proc /run /sbin /srv /sys /usr /var /home /mnt /media /snap`. macOS adds `/System /Library /Applications /Users /private /Volumes`. Windows: `C:\Windows`, `C:\Program Files`, `C:\Program Files (x86)`, `C:\ProgramData`, `C:\Users`. |
| `trash` | The state directory of the product and every parent of it, what lies in it, and a directory named `.nurt`, `.nurt.trash`, `nurt.log`, `nurt.trash` or `.nurt-rescue`. |
| `mount_point` | The root of a mount. |

The protection covers the directory itself, not the files in it: a file such as `/etc/hosts` follows the ordinary rules of the approval above. `erase`, which cannot be undone, also refuses everything that lies in a system directory.

A refusal of the system while a directory tree is read for removal (`E_PERMISSION`) does not suggest `privilege: elevated` either: the `fix` of a removal is never an elevated removal of a tree.

## Space before a write

Before the first change of an effect, Nurt adds up the bytes that its changes add on each volume and compares the sum with the free space of the volume, after the quota of the account when `space.quota_aware` is `true`. A write that does not fit ends with `E_NO_SPACE` before anything changes; the error names the volume and the first target and gives the numbers in `details`: `needed`, `available` and `missing`, in bytes.

A write that fits but leaves less free space than `space.warn_below` (default `1gib`; `0` turns the note off) is applied, and the report carries the note `low_space` of the severity `warning`, which stays at the verbosity `quiet`. Only the space of the write itself can stop an operation; the space for the previous content in the trash never does: without it the operation runs and is marked irreversible.

The check covers the commands that know the size of what they write before they write it: `write`, `edit`, `patch`, `convert`, `copy` (not a block clone), `move` between volumes, `archive.extract` and the notebook commands. `compress`, `decompress`, `archive.create`, `download` and `git.clone` write an amount that depends on the compression or on the remote side, so they are not checked.

The sum counts the growth of each file (the size after the change minus the size before it), so overwriting a file needs only the difference, and deleting or shrinking a file adds nothing. A command that does not declare the size of its result is not checked; the write then reports a full volume itself.

The space that the [journal](trash.md) needs to keep the previous content never causes a refusal. When it is missing, the operation runs and the report carries the alert described there.

## Errors

An error carries a stable code. [Error codes](../../spec/errors.md) lists the codes, the stage that reports each and the status of the C interface.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
