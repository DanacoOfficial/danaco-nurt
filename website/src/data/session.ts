// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/data/session.ts
// Responsibility:   The terminal session played on the home page: a change of three files and its undo, recorded on 2026-12-06 with nurt 0.1.8 from the release archive x86_64-unknown-linux-gnu, the program read from standard input in the directory app. The text is the output of the program; the directory is shortened to /home/user/app, the paths of the output are relative to the base directory of the session, the numbers of the journal entries are those of the recording, and the differences of a.go and c.go, after the replacement and after the undo, and the note many_per_file are left out.
// Dependencies:     none.
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

export type SessionTone = 'prompt' | 'indicator' | 'input' | 'plain' | 'status' | 'dim' | 'removed' | 'added' | 'heading';

export interface SessionSegment {
  readonly text: string;
  readonly tone: SessionTone;
}

export interface SessionLine {
  readonly kind: 'input' | 'output' | 'pause';
  readonly segments: readonly SessionSegment[];
  /** The step of the explanation beside the window that this line illustrates: 0 check, 1 run, 2 report, 3 undo. */
  readonly step?: number;
}

const prompt: SessionSegment[] = [
  { text: 'nurt', tone: 'prompt' },
  { text: '〉 ', tone: 'indicator' },
];

const input = (text: string): SessionLine => ({ kind: 'input', segments: [...prompt, { text, tone: 'input' }] });
const output = (...segments: SessionSegment[]): SessionLine => ({ kind: 'output', segments });
const plain = (text: string): SessionSegment => ({ text, tone: 'plain' });
const dim = (text: string): SessionSegment => ({ text, tone: 'dim' });

export const sessionVersion = '0.1.8';

export const sessionLines: readonly SessionLine[] = [
  { ...input('replace /oldName\\(/ "newName(" in: ["/home/user/app/src"] glob: "**/*.go"'), step: 0 },
  { ...output({ text: 'OK', tone: 'status' }, plain(' replace · 5 repl · 3 files · lines +3 −3 · '), dim('undo 48')), step: 1 },
  { ...output(plain('  src/a.go  1 repl  39b → 39b  '), dim('cce465fb → 941cb0c2')), step: 2 },
  output(plain('  src/b.go  2 repl  52b → 52b  '), dim('0a796811 → 080f97dc')),
  output(plain('  src/c.go  2 repl  52b → 52b  '), dim('dbdfe9dc → 2326a606')),
  output({ text: 'diff (3 hunks)', tone: 'heading' }),
  output(dim('  src/b.go:1')),
  output(dim('      func B() int {')),
  output({ text: '    -     return oldName(3) + oldName(4)', tone: 'removed' }),
  output({ text: '    +     return newName(3) + newName(4)', tone: 'added' }),
  output(dim('      }')),
  { kind: 'pause', segments: [] },
  { ...input('undo'), step: 3 },
  output({ text: 'OK', tone: 'status' }, plain(' undo · 3 files · lines +3 −3 · '), dim('redo 49')),
  output(plain('  src/c.go  +1 −1  52b → 52b  '), dim('2326a606 → dbdfe9dc')),
  output(plain('  src/b.go  +1 −1  52b → 52b  '), dim('080f97dc → 0a796811')),
  output(plain('  src/a.go  +1 −1  39b → 39b  '), dim('941cb0c2 → cce465fb')),
  output({ text: 'diff (3 hunks)', tone: 'heading' }),
  output(dim('  src/b.go:1')),
  output(dim('      func B() int {')),
  output({ text: '    -     return newName(3) + newName(4)', tone: 'removed' }),
  output({ text: '    +     return oldName(3) + oldName(4)', tone: 'added' }),
  output(dim('      }')),
];

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
