// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           bench/suites/projects/build-model/src/store.ts
// Responsibility:   Generic in-memory store with indexes and change notification for the model project.
// Dependencies:     model
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

import { Entity, Predicate, Result, failure, success } from "./model";

export type StoreEvent<T> =
  | { kind: "added"; value: T }
  | { kind: "removed"; value: T }
  | { kind: "cleared" };

export type Listener<T> = (event: StoreEvent<T>) => void;

export class Store<T extends Entity> {
  private readonly items = new Map<number, T>();
  private readonly byTag = new Map<string, Set<number>>();
  private readonly listeners: Listener<T>[] = [];

  public subscribe(listener: Listener<T>): () => void {
    this.listeners.push(listener);
    return () => {
      const position = this.listeners.indexOf(listener);
      if (position >= 0) {
        this.listeners.splice(position, 1);
      }
    };
  }

  public add(value: T): Result<T> {
    if (this.items.has(value.id)) {
      return failure(`duplicate id ${value.id}`);
    }
    this.items.set(value.id, value);
    for (const tag of value.tags) {
      const ids = this.byTag.get(tag) ?? new Set<number>();
      ids.add(value.id);
      this.byTag.set(tag, ids);
    }
    this.emit({ kind: "added", value });
    return success(value);
  }

  public remove(id: number): Result<T> {
    const value = this.items.get(id);
    if (value === undefined) {
      return failure(`unknown id ${id}`);
    }
    this.items.delete(id);
    for (const tag of value.tags) {
      this.byTag.get(tag)?.delete(id);
    }
    this.emit({ kind: "removed", value });
    return success(value);
  }

  public clear(): void {
    this.items.clear();
    this.byTag.clear();
    this.emit({ kind: "cleared" });
  }

  public get size(): number {
    return this.items.size;
  }

  public withTag(tag: string): T[] {
    const ids = this.byTag.get(tag);
    if (ids === undefined) {
      return [];
    }
    const found: T[] = [];
    for (const id of ids) {
      const value = this.items.get(id);
      if (value !== undefined) {
        found.push(value);
      }
    }
    return found;
  }

  public filter(test: Predicate<T>): T[] {
    return [...this.items.values()].filter(test);
  }

  private emit(event: StoreEvent<T>): void {
    for (const listener of this.listeners.slice()) {
      listener(event);
    }
  }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
