# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# https://github.com/DanacoOfficial | support@danaco-group.pl
#
# Module:           tools/ci/changed-packages.jq
# Responsibility:   Program of jq that selects the workspace packages touched by a change and the packages that depend on them.
# Dependencies:     jq
# Author:           Danaco Official
# Version:          0.1.10, 2026-12-08
# License:          see the LICENSE file or https://www.danaco-group.pl

# Input: the output of `cargo metadata --format-version 1`. Variables: $root,
# the root of the repository with a trailing slash, and $files, the changed
# files, one per line. Output: the cargo arguments `-p <name>`, separated by
# spaces.

# Workspace packages with the directory of their manifest, relative to the
# root of the repository and ending with a slash.
(.workspace_members) as $members
| [.packages[] | select(.id as $id | $members | index($id))
   | {id, name, dir: (.manifest_path | ltrimstr($root) | sub("Cargo\\.toml$"; ""))}] as $packages
# The package of a file is the one with the longest directory that holds it.
| [($files | split("\n"))[] as $file
   | [$packages[] | select(.dir as $dir | $dir != "" and ($file | startswith($dir)))]
   | sort_by(.dir | length) | last | select(. != null) | .id] as $touched
# Workspace packages that depend on a package of the set, until no package
# is added.
| [.resolve.nodes[] | select(.id as $id | $members | index($id))
   | {id, deps: [.deps[].pkg]}] as $nodes
| {set: ($touched | unique), size: -1}
| until(.size == (.set | length);
    .size = (.set | length)
    | .set as $set
    | .set = ([$set[], ($nodes[] | select(any(.deps[]; . as $dep | $set | index($dep))) | .id)] | unique))
| .set as $set
| [$packages[] | select(.id as $id | $set | index($id)) | .name] | sort
| map("-p " + .) | join(" ")

# Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
# Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
# Support: support@danaco-group.pl
