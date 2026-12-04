import { read, @@(type Options)@@ } from './reader.ts';
@@(import type { Result } from './result.ts';)@@
@@(export type { Result };)@@
@@(export type Pair<A, B> = [A, B];)@@
@@(export interface Named {
  name: string;
})@@
export { read };
