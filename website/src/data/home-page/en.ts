// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/data/home-page/en.ts
// Responsibility:   Content of the home page in English, the source language.
// Dependencies:     website.src.data.facts, website.src.data.home-page.types
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import { commandCount } from '../facts';
import type { HomeContent } from './types';

export const homeEn: HomeContent = {
  hero: {
    eyebrow: 'Command shell and language',
    title: 'Every change can be undone.',
    lead: `Danaco Nurt is a command shell and scripting language for Linux, Windows and macOS. It provides ${commandCount} commands for files, text, structured data, source code, Git repositories, processes and system configuration. Every program is validated before it runs, and every file system change is recorded in a log and can be rolled back.`,
    note: 'For administrators, developers and AI agents: in the terminal, over the Model Context Protocol and as a library.',
    sceneLabel: 'The mark of Danaco Nurt in brushed silver and gold: the chevron back and the chevron forward',
    sceneCaption: 'Back and forward: a change and its undo',
  },
  pillars: {
    eyebrow: 'Why Nurt',
    title: 'Full control over every change',
    cards: [
      { icon: 'undo-2', title: 'Rollback of changes', text: 'Every file modification is recorded in a change log. The history command lists completed operations, undo restores the state before a selected operation, and redo applies it again.', path: '/product/trash-and-undo/', shell: false, program: 'history limit: 5\nundo 18' },
      { icon: 'scan-search', title: 'Validation before execution', text: 'Nurt verifies command names, parameters and value types before making any change. An error message includes a code, the location in the program and a proposed fix.', path: '/product/language/', shell: true, program: 'nurt check -e \'remove "/home/user/app/build"\'' },
      { icon: 'braces', title: 'Structured data instead of text', text: 'Commands pass results as records with named fields, such as path, size and modified. Filtering and sorting refer to fields by name, with no text parsing.', path: '/product/language/', shell: false, program: 'find "/home/user/app" glob: "**/*.go"\n  |> filter size > 1mb\n  |> sort size order: desc\n  |> first 5' },
      { icon: 'file-text', title: 'A report of every change', text: 'After each run Nurt returns a report: the changed files, the number of modifications, the sizes before and after, and the differences. The report is available as text, JSON and Markdown, and its schema is published.', path: '/product/effect-reports/', shell: false, program: 'replace /oldName\\(/ "newName(" in: ["/home/user/app/src"] glob: "**/*.go"' },
      { icon: 'bot', title: 'Built for AI agents', text: 'The same engine runs as a command line program, a Model Context Protocol server, a JSON-RPC server, a language server (LSP) and a C library. An agent uses the same validation, report and change log as a terminal user.', path: '/product/ai-agents/', shell: true, program: 'nurt mcp --stdio\nnurt serve --stdio' },
      { icon: 'boxes', title: 'One executable, no dependencies', text: 'Support for Git, archives, HTTP, documents and system administration is built into the program. Nurt does not require git, curl, unzip or any other external tool.', path: '/product/platforms/', shell: false, program: 'git.status "/home/user/app"\narchive.list "/home/user/dl/data.zip"\nhttp.request "https://example.com/health" |> assert count: 1' },
      { icon: 'terminal', title: 'Compatible with existing scripts', text: 'Nurt runs cmd batch files, PowerShell scripts, JavaScript programs and npm installs without PowerShell, .NET or Node.js. File changes made by these scripts are recorded in the log and can be rolled back.', path: '/product/features/', shell: true, program: 'pwsh -Command "Remove-Item /tmp/x.txt"\nnurt undo' },
    ],
  },
  statement: {
    eyebrow: 'The creator',
    quote: 'I did not want another shell. I wanted a language made for the age of AI. A language that gives full awareness of changes before they are made, full transparency after they are made, and full control over undoing each of them. When I did not find such a solution, I designed it from scratch.',
    role: 'creator of Danaco Nurt',
  },
  how: {
    eyebrow: 'How it works',
    title: 'Write a program. Review the report. Roll back if needed.',
    lead: 'A Nurt program is a sequence of commands joined by the |> operator. Each command processes the records returned by the previous one and passes its result on.',
    programTitle: 'nurt: list the 20 largest Go files changed during the last day',
    program: 'find "/home/user/project" glob: "**/*.go"\n  |> filter size > 1mb and modified > ago(24h)\n  |> sort size order: desc\n  |> first 20',
    sessionTitle: 'nurt 0.1.8: change three files, then undo',
    sessionReplay: 'Play again',
    sessionCaption: 'From a session of nurt 0.1.8: a replacement in three files and its undo.',
    points: [
      { title: 'Validation', text: 'Nurt parses the program and checks it against the command definitions. An invalid name, parameter or value type stops execution before any change is made.' },
      { title: 'Execution', text: 'Commands pass records with named fields to one another. All operations are built into the program and behave the same on Linux, Windows and macOS.' },
      { title: 'Report', text: 'Execution ends with a change report in text, JSON or Markdown format.' },
      { title: 'Rollback', text: 'File changes are recorded in the operation log and the trash: history lists the operations, undo reverts them and redo applies them again.' },
    ],
  },
  numbers: {
    eyebrow: 'In numbers',
    title: 'Danaco Nurt in numbers',
    lead: 'The number of commands, the size of the source code, and the results of the tests and of the comparison with Git for release 0.1.8.',
  },
  ai: {
    eyebrow: 'For AI labs and agent engines',
    title: 'One tool for AI models and agents',
    lead: 'An AI agent gets one tool with a published definition: programs are validated before execution, results return as a structured report, and a faulty change can be rolled back. AI labs receive training packages and a benchmark of 720 tasks.',
    action: 'What AI labs and agent engines get',
    cards: [
      { icon: 'bot', title: 'For agent engines', text: 'Integration through a program call, a Model Context Protocol server, a JSON-RPC server or a C library. Before execution the host receives the paths, network addresses and programs that the agent program affects.', path: '/ai/agent-engines/' },
      { icon: 'cpu', title: 'For model labs', text: 'The tool definition in eight formats, in English and Polish, fixed error codes with proposed fixes, and versioned interfaces.', path: '/ai/model-labs/' },
      { icon: 'database', title: 'Training packages', text: 'Task and program pairs verified by Nurt, in chat and tool-call formats, with the tool definitions and a documentation corpus.', path: '/ai/training-packages/' },
      { icon: 'gauge', title: 'The benchmark of tasks', text: '720 tasks in 12 domains comparing Danaco Nurt with bash and PowerShell as the tool of an AI agent.', path: '/ai/benchmark/' },
    ],
  },
  design: {
    eyebrow: 'Design',
    title: 'Back in silver, forward in gold',
    lead: 'The Danaco Nurt mark consists of two chevrons: the silver one points back and the gold one forward, for rollback and change. The brand guidelines and identity files are available for download.',
    cards: [
      { icon: 'layers', title: 'The design of Nurt', text: 'The concept of the mark, its construction, colours, typography and the use of the identity in the product.', path: '/design/overview/' },
      { icon: 'pen-line', title: 'Mark, colour and type', text: 'The grid, the angle and the tones of the mark, the palette with contrast ratios, the typeface of the name and the variants for every ground.', path: '/design/mark-and-colour/' },
      { icon: 'download', title: 'Identity files', text: 'The guidelines, the vector and raster files, the icons, the print specification and the colour tokens to download.', path: '/design/identity/' },
    ],
  },
  quality: {
    eyebrow: 'Quality',
    title: 'Tested, compared and measured',
    lead: 'Results of the tests, the comparison with Git and the performance measurements for the current release, with a description of the methods.',
    cards: [
      { icon: 'flask-conical', title: 'Testing', text: 'Unit and integration tests, supported platforms and scenarios on a clean system installation.', path: '/quality/testing/' },
      { icon: 'scale', title: 'Conformance', text: 'Comparison of the git.* commands with Git in 778 scenarios, the language specification and the conformance tests of the libraries.', path: '/quality/conformance/' },
      { icon: 'gauge', title: 'Performance', text: 'The cost of the change log, execution limits and the results of the task benchmark.', path: '/quality/performance/' },
      { icon: 'shield-check', title: 'Security and supply chain', text: 'Vulnerability reporting, security advisories, the dependency policy, and signatures of commits and releases.', path: '/quality/supply-chain/' },
    ],
  },
  docs: {
    eyebrow: 'Documentation',
    title: 'A page for every command',
    lead: 'The guide, the cookbook of ready programs, the reference of every command and the specification of the language.',
    cards: [
      { icon: 'rocket', title: 'Guide', text: 'Installation, first steps, the language, the command line, the change report, the log and configuration.', path: '/docs/guide/' },
      { icon: 'book-open', title: 'Cookbook', text: 'Ready programs for common tasks, from editing many files to administration.', path: '/docs/cookbook/' },
      { icon: 'terminal', title: 'Commands', text: `A dedicated page for each of the ${commandCount} commands: parameters, default values and examples.`, path: '/docs/commands/' },
      { icon: 'library', title: 'Specification', text: 'The language, the syntax tree, the catalog, the report, the log, errors and configuration.', path: '/docs/specification/' },
    ],
  },
  cta: {
    title: 'Install it, change a file, take the change back',
    text: 'Install Nurt, make your first change, review the report and roll it back with a single command.',
    primary: 'Install Danaco Nurt',
    secondary: 'Read the first steps',
  },
};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
