// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/scripts/charts/sources.mjs
// Responsibility:   Reads the data of the charts from the repository beside website/: the command catalog, the benchmark tasks, the crate graph, the error codes, the changelog, the release targets and the recorded runs of the site. Every reader returns plain data and stops the build with a clear message when a file does not have the expected form, so a chart is never drawn from a misread file.
// Dependencies:     node:fs, node:path
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-17
// License:          see the LICENSE file or https://www.danaco-group.pl

import { existsSync, readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';

/** Reads a text file of the repository; `root` is the directory that holds website/. */
function readText(root, file) {
  const location = path.join(root, file);
  if (!existsSync(location)) {
    throw new Error(`charts: file not found: ${file} (the build must run in the website directory of a complete checkout)`);
  }
  return readFileSync(location, 'utf8');
}

/** Splits the text of a TOML file into the header lines and the blocks that start with a table header. */
function tomlBlocks(text) {
  const blocks = [];
  let current = null;
  for (const line of text.split('\n')) {
    const header = /^\[\[?([^\]]+)\]\]?\s*$/.exec(line);
    if (header) {
      current = { header: header[1], double: line.startsWith('[['), values: {} };
      blocks.push(current);
      continue;
    }
    const pair = /^([A-Za-z0-9_-]+)\s*=\s*(.*?)\s*$/.exec(line);
    if (pair && current) {
      current.values[pair[1]] = parseValue(pair[2]);
    }
  }
  return blocks;
}

/** Reads a TOML value of the forms the sources use: a string, an integer, a boolean or a one-line array of strings. */
function parseValue(raw) {
  if (/^".*"$/.test(raw)) return raw.slice(1, -1);
  if (/^-?\d+$/.test(raw)) return Number(raw);
  if (raw === 'true') return true;
  if (raw === 'false') return false;
  if (raw.startsWith('[')) return [...raw.matchAll(/"([^"]*)"/g)].map((match) => match[1]);
  return raw;
}

/** The command catalog: the groups of catalog/_index.toml, each checked against the commands its file defines. */
export function readCatalog(root) {
  const index = readText(root, 'catalog/_index.toml');
  const blocks = tomlBlocks(index);
  const indexTotal = Number(/^total\s*=\s*(\d+)/m.exec(index)?.[1]);
  const groups = blocks
    .filter((block) => block.header === 'file')
    .map((block) => {
      const file = readText(root, `catalog/${block.values.file}`);
      const counted = (file.match(/^\[\[command\]\]/gm) ?? []).length;
      if (counted !== block.values.commands) {
        throw new Error(`charts: catalog/${block.values.file} defines ${counted} commands but catalog/_index.toml says ${block.values.commands}`);
      }
      return { name: block.values.name, summary: block.values.summary, commands: counted };
    });
  const sum = groups.reduce((acc, group) => acc + group.commands, 0);
  if (!Number.isFinite(indexTotal) || sum !== indexTotal) {
    throw new Error(`charts: the groups of catalog/_index.toml add up to ${sum} commands but its total is ${indexTotal}`);
  }
  return { total: sum, groups };
}

/** The benchmark tasks: for each domain the public tasks (files of bench/tasks) and the held-out tasks (holdout.json), by platform. */
export function readBenchmark(root) {
  const base = path.join(root, 'bench/tasks');
  if (!existsSync(base)) {
    throw new Error('charts: directory not found: bench/tasks');
  }
  const platforms = ['linux', 'windows', 'cross'];
  const domains = readdirSync(base)
    .filter((name) => /^\d\d-/.test(name))
    .sort()
    .map((directory) => {
      const record = { id: Number(directory.slice(0, 2)), slug: directory.slice(3), public: { linux: 0, windows: 0, cross: 0 }, held: { linux: 0, windows: 0, cross: 0 } };
      for (const name of readdirSync(path.join(base, directory)).filter((file) => file.endsWith('.json'))) {
        const task = JSON.parse(readFileSync(path.join(base, directory, name), 'utf8'));
        if (!platforms.includes(task.platform)) {
          throw new Error(`charts: bench/tasks/${directory}/${name} has the platform ${task.platform}`);
        }
        if (task.domain !== record.id) {
          throw new Error(`charts: bench/tasks/${directory}/${name} has the domain ${task.domain}`);
        }
        record.public[task.platform] += 1;
      }
      return record;
    });
  const holdout = JSON.parse(readText(root, 'bench/tasks/holdout.json')).tasks;
  for (const task of holdout) {
    const domain = domains.find((entry) => entry.id === task.domain);
    if (!domain || !platforms.includes(task.platform)) {
      throw new Error(`charts: bench/tasks/holdout.json lists ${task.id} with the domain ${task.domain} and the platform ${task.platform}`);
    }
    domain.held[task.platform] += 1;
  }
  return { platforms, domains };
}

/** The crate graph of tables/crate-graph.toml: the layers from the lowest and the number of crates of each (reserved entries do not count). */
export function readCrateGraph(root) {
  const blocks = tomlBlocks(readText(root, 'tables/crate-graph.toml'));
  const layers = blocks.filter((block) => block.header === 'layer').map((block) => ({ name: block.values.name, summary: block.values.summary, crates: 0 }));
  if (layers.length === 0) {
    throw new Error('charts: tables/crate-graph.toml defines no layer');
  }
  for (const block of blocks.filter((entry) => entry.header.startsWith('crate.'))) {
    if (block.values.reserved === true) continue;
    const layer = layers.find((entry) => entry.name === block.values.layer);
    if (!layer) {
      throw new Error(`charts: the crate ${block.header.slice(6)} of tables/crate-graph.toml names the unknown layer ${block.values.layer}`);
    }
    layer.crates += 1;
  }
  return { layers };
}

/** The error codes of spec/errors.md: the steps of an execution and the number of codes that can occur in each. */
export function readErrors(root) {
  const lines = readText(root, 'spec/errors.md').split('\n');
  const steps = [];
  for (const line of lines) {
    const row = /^\| \x60(\d+a?)\x60 \| \x60([a-z]+)\x60 \| (.+?) \|$/.exec(line);
    if (row) steps.push({ stage: row[1], name: row[2], effect: row[3], codes: 0 });
  }
  const codes = [];
  for (const line of lines) {
    const row = /^\| \x60(E_[A-Z0-9_]+)\x60 \| ([0-9a, ]+) \| \x60/.exec(line);
    if (!row) continue;
    const stages = row[2].split(',').map((stage) => stage.trim());
    for (const stage of stages) {
      const step = steps.find((entry) => entry.stage === stage);
      if (!step) {
        throw new Error(`charts: spec/errors.md lists ${row[1]} at the unknown step ${stage}`);
      }
      step.codes += 1;
    }
    codes.push(row[1]);
  }
  if (steps.length === 0 || codes.length === 0) {
    throw new Error('charts: spec/errors.md has no table of steps or no table of codes in the expected form');
  }
  return { steps, codeCount: codes.length };
}

/** The version of the site, read from config/site.ts; the release charts stop at it. */
export function readSiteVersion(root) {
  const match = /^\s*version:\s*'(\d+\.\d+\.\d+)'/m.exec(readText(root, 'website/config/site.ts'));
  if (!match) {
    throw new Error('charts: website/config/site.ts has no version');
  }
  return match[1];
}

/** Compares two versions of the form major.minor.patch; the result is negative when `a` is the older one. */
function compareVersions(a, b) {
  const left = a.split('.').map(Number);
  const right = b.split('.').map(Number);
  for (let index = 0; index < 3; index += 1) {
    if (left[index] !== right[index]) return left[index] - right[index];
  }
  return 0;
}

/** The releases of CHANGELOG.md up to the version of the site: the date and the number of entries under Added, Changed, Fixed and the other headings. */
export function readReleases(root) {
  const limit = readSiteVersion(root);
  const releases = [];
  let current = null;
  let kind = null;
  for (const line of readText(root, 'CHANGELOG.md').split('\n')) {
    const heading = /^## \[(\d+\.\d+\.\d+)\] - (\d{4}-\d{2}-\d{2})\s*$/.exec(line);
    if (heading) {
      current = { version: heading[1], date: heading[2], added: 0, changed: 0, fixed: 0, other: 0 };
      releases.push(current);
      kind = null;
      continue;
    }
    if (/^## /.test(line)) {
      current = null;
      continue;
    }
    if (!current) continue;
    const section = /^### (.+?)\s*$/.exec(line);
    if (section) {
      kind = { Added: 'added', Changed: 'changed', Fixed: 'fixed' }[section[1]] ?? 'other';
      continue;
    }
    if (kind && /^- /.test(line)) current[kind] += 1;
  }
  const published = releases.filter((release) => compareVersions(release.version, limit) <= 0).sort((a, b) => compareVersions(a.version, b.version));
  if (published.length === 0) {
    throw new Error('charts: CHANGELOG.md has no release up to the version of the site');
  }
  return { limit, releases: published };
}

/** The release targets of packaging/README.md: for each system and architecture the archive formats. */
export function readTargets(root) {
  const lines = readText(root, 'packaging/README.md').split('\n');
  const start = lines.findIndex((line) => /^## Release archives\s*$/.test(line));
  if (start < 0) {
    throw new Error('charts: packaging/README.md has no section "Release archives"');
  }
  const systems = [
    { id: 'linux-gnu', pattern: /-unknown-linux-gnu$/, formats: { x86_64: new Set(), aarch64: new Set() } },
    { id: 'linux-musl', pattern: /-unknown-linux-musl$/, formats: { x86_64: new Set(), aarch64: new Set() } },
    { id: 'macos', pattern: /-apple-darwin$/, formats: { x86_64: new Set(), aarch64: new Set() } },
    { id: 'windows', pattern: /-pc-windows-msvc$/, formats: { x86_64: new Set(), aarch64: new Set() } },
  ];
  for (const line of lines.slice(start + 1)) {
    if (/^## /.test(line)) break;
    if (!line.startsWith('| \x60')) continue;
    const cells = line.split('|').map((cell) => cell.trim());
    const targets = [...cells[1].matchAll(/\x60([a-z0-9_]+-[a-z0-9_-]+)\x60/g)].map((match) => match[1]);
    const formats = [];
    if (/\.tar\.gz/.test(cells[2])) formats.push('tar.gz');
    if (/\.zip/.test(cells[2])) formats.push('zip');
    if (/-setup\.exe/.test(cells[2])) formats.push('setup.exe');
    for (const target of targets) {
      const system = systems.find((entry) => entry.pattern.test(target));
      const architecture = target.split('-')[0];
      if (!system || !(architecture in system.formats)) continue;
      formats.forEach((format) => system.formats[architecture].add(format));
    }
  }
  const result = systems.map((system) => ({
    id: system.id,
    formats: { x86_64: [...system.formats.x86_64], aarch64: [...system.formats.aarch64] },
  }));
  if (result.some((system) => system.formats.x86_64.length === 0 || system.formats.aarch64.length === 0)) {
    throw new Error('charts: packaging/README.md does not list an archive of every system and architecture in its table of release archives');
  }
  return { systems: result };
}

/** The recorded runs of the site (website/src/data/measured-runs.json), updated when a run is recorded for a release. */
export function readRuns(root) {
  const data = JSON.parse(readText(root, 'website/src/data/measured-runs.json'));
  for (const run of data.runs) {
    for (const field of ['id', 'label', 'passed', 'failed', 'skipped']) {
      if (run[field] === undefined) {
        throw new Error(`charts: the run ${run.id ?? '?'} of measured-runs.json has no field ${field}`);
      }
    }
  }
  return data;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
