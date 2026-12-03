// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website.src.data.session
// Responsibility:   The terminal session played on the home page: a change of three files and its undo, recorded on 2026-12-03 with nurt 0.1.6 from the release archive x86_64-unknown-linux-gnu in an interactive session started in the directory app. The text is the output of the program; the directory is shortened to /home/user/app, the paths of the output are relative to the base directory of the session, the numbers of the journal entries are those of the recording, and the differences of a.go and c.go, after the replacement and after the undo, and the note many_per_file are left out.
// Dependencies:     none.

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

export const sessionVersion = '0.1.6';

export const sessionLines: readonly SessionLine[] = [
  { ...input('replace /oldName\\(/ "newName(" in: ["/home/user/app/src"] glob: "**/*.go"'), step: 0 },
  { ...output({ text: 'OK', tone: 'status' }, plain(' replace · 5 repl · 3 files · lines +3 −3 · '), dim('undo 1000000008587')), step: 1 },
  { ...output(plain('  src/a.go  1 repl  49b → 49b  '), dim('482ca352 → 81630e88')), step: 2 },
  output(plain('  src/b.go  2 repl  62b → 62b  '), dim('c280e104 → 1e416657')),
  output(plain('  src/c.go  2 repl  62b → 62b  '), dim('44ae883b → 9decef5a')),
  output({ text: 'diff (3 hunks)', tone: 'heading' }),
  output(dim('  src/b.go:1')),
  output(dim('      func B() int {')),
  output({ text: '    -     return oldName(3) + oldName(4)', tone: 'removed' }),
  output({ text: '    +     return newName(3) + newName(4)', tone: 'added' }),
  { kind: 'pause', segments: [] },
  { ...input('undo'), step: 3 },
  output({ text: 'OK', tone: 'status' }, plain(' undo · 3 files · lines +3 −3 · '), dim('redo 1000000008588')),
  output(plain('  src/c.go  +1 −1  62b → 62b  '), dim('9decef5a → 44ae883b')),
  output(plain('  src/b.go  +1 −1  62b → 62b  '), dim('1e416657 → c280e104')),
  output(plain('  src/a.go  +1 −1  49b → 49b  '), dim('81630e88 → 482ca352')),
  output({ text: 'diff (3 hunks)', tone: 'heading' }),
  output(dim('  src/b.go:1')),
  output(dim('      func B() int {')),
  output({ text: '    -     return newName(3) + newName(4)', tone: 'removed' }),
  output({ text: '    +     return oldName(3) + oldName(4)', tone: 'added' }),
];
