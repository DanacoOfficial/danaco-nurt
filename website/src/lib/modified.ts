// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/lib/modified.ts
// Responsibility:   The date of the last change of a source file of the repository, read once from the history of git, for the modification date of a page in its metadata and in the sitemap. Without git or outside a repository every date is unknown.
// Dependencies:     node:child_process
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import { execFileSync } from 'node:child_process';

/** Directories whose files are the sources of pages. */
const sourceDirectories = ['docs', 'spec', 'website/src/content', 'website/translations'];

let dates: Map<string, string> | undefined;

// Reads the modification dates of the pages.
function readDates(): Map<string, string> {
  const result = new Map<string, string>();
  try {
    const top = execFileSync('git', ['rev-parse', '--show-toplevel'], { encoding: 'utf8' }).trim();
    const log = execFileSync('git', ['log', '--format=@%cI', '--name-only', '--no-renames', 'HEAD', '--', ...sourceDirectories], {
      cwd: top,
      encoding: 'utf8',
      maxBuffer: 256 * 1024 * 1024,
    });
    let date: string | undefined;
    for (const line of log.split('\n')) {
      if (line.startsWith('@')) {
        date = line.slice(1);
      } else if (line !== '' && date !== undefined && !result.has(line)) {
        result.set(line, date);
      }
    }
  } catch {
    result.clear();
  }
  return result;
}

/** The date of the last commit that changed the file, as an ISO 8601 date, or undefined when it is not known. */
export function fileModified(repositoryPath: string | undefined): string | undefined {
  if (!repositoryPath) {
    return undefined;
  }
  dates ??= readDates();
  const date = dates.get(repositoryPath.replace(/^\/+/, ''));
  return date ? new Date(date).toISOString().slice(0, 10) : undefined;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
