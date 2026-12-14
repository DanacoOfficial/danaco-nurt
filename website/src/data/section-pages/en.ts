// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           website/src/data/section-pages/en.ts
// Responsibility:   The English content of the landing pages of the sections. Every statement summarises a page of the section; figures that the build counts come from website.src.data.facts.
// Dependencies:     website.src.data.section-pages.types
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

import type { SectionPagesContent } from './types';

export const sectionPagesEn: SectionPagesContent = {
  common: { indexEyebrow: 'All pages', indexTitle: 'Every page of this section' },

  product: {
    program: {
      eyebrow: 'The product',
      title: 'A command shell with program validation and change rollback',
      lead: 'Danaco Nurt combines in a single executable 230 commands for files, text, structured data, source code, Git repositories, processes and the configuration of Linux, Windows and macOS.',
      points: [
        { title: 'Validation before execution', text: 'Nurt verifies command names, parameters and value types before making any change. An error message includes a code, the location in the program and a proposed fix.' },
        { title: 'Rollback of changes', text: 'Every file modification is recorded in a change log. The history command lists completed operations, undo restores the state before a selected operation, and redo applies it again.' },
        { title: 'A report of every change', text: 'After each run Nurt returns a change report in text, JSON or Markdown format, conforming to a published schema.' },
        { title: 'No external tools', text: 'Support for Git, archives, HTTP, documents and system administration is built into the program. Nurt does not require git, curl, unzip or any other tool.' },
      ],
      programs: [
        {
          title: 'nurt: the 20 largest Go files changed during the last day',
          code: 'find "/home/user/project" glob: "**/*.go"\n  |> filter size > 1mb and modified > ago(24h)\n  |> sort size order: desc\n  |> first 20',
          caption: 'find returns records with the fields size and modified, so filter and sort refer to them by name, with no text parsing.',
        },
        {
          title: 'nurt: a replacement that states how many files it expects',
          code: 'search /oldName\\(/ "/srv/app/src" glob: "**/*.go"\n  |> assert paths: 12\n  |> replace "newName("',
          caption: 'If search does not find exactly 12 files, the program ends with E_ASSERT and replace makes no changes.',
        },
        {
          title: 'nurt: review the log and take an operation back',
          code: 'history limit: 5\nundo 18',
          caption: 'history lists the last five operations, and undo 18 restores the files to their state before operation 18.',
        },
      ],
    },
    numbers: { eyebrow: 'In numbers', title: 'Full functionality in a single executable' },
    map: {
      eyebrow: 'Commands',
      title: 'Commands by area of application',
      lead: '230 commands in 11 groups. Each command has a documentation page describing its parameters, with examples.',
      action: 'All capabilities',
      cells: [
        { icon: 'folder-tree', title: 'Files and directories', code: 'list find info read lines write copy move remove rename create attributes', note: 'Every change, including the deletion of a file, is recorded in the log and can be rolled back.' },
        { icon: 'file-pen', title: 'Text', code: 'search replace insert edit diff patch hash convert', note: 'Search and replace of text, regular expressions and syntax patterns; edit applies a set of changes to a file atomically.' },
        { icon: 'table', title: 'Records', code: 'filter select sort first last skip count group summarize distinct', note: 'Filtering, sorting, grouping and aggregation of the results of any command, such as find or processes.' },
        { icon: 'braces', title: 'Structured data', code: 'set query sql', note: 'Reading and editing JSON, YAML, TOML, XML, INI and CSV files by key path while preserving formatting, jq filters, and SQL queries on SQLite databases.' },
        { icon: 'file-code', title: 'Source code', code: 'code.symbols code.definition code.references code.rename', note: 'Thirteen code analysis commands: symbol listings, lookup of definitions and references, and syntax-aware renaming.' },
        { icon: 'git-branch', title: 'Version control', code: 'git.status git.diff git.commit git.rebase git.push', note: 'Twenty-three Git commands built into the program, with no dependency on an installed git client.' },
        { icon: 'archive', title: 'Archives', code: 'archive.list archive.extract archive.create compress decompress', note: 'Creating, listing and extracting archives, and compressing and decompressing files.' },
        { icon: 'globe', title: 'Network', code: 'http.request http.download network.ping network.resolve', note: 'A downloaded file can be rolled back; a request that modifies server state is marked as irreversible in the report.' },
        { icon: 'activity', title: 'Processes', code: 'run jobs retry stop processes ports suspend resume', note: 'run starts a program without a system shell; a long-running process continues in the background.' },
        { icon: 'server', title: 'System administration', code: 'services start restart enable disable windows.cim', note: 'Thirty-four commands for managing services, accounts, groups, mounts, disks, the firewall, routes, DNS and system time.' },
        { icon: 'calendar', title: 'Scheduling', code: 'schedule.create schedule.list schedule.run schedule.history', note: 'One syntax for cron, systemd timers, launchd and the Windows Task Scheduler.' },
      ],
    },
    audiences: {
      eyebrow: 'Applications',
      title: 'For administrators, DevOps teams and AI platforms',
      panels: [
        {
          icon: 'terminal',
          title: 'Administrators and developers',
          points: ['A mistaken remove or replace can be rolled back with a single command.', 'A program with an error is not executed and modifies no file.', 'Seven common scenarios with ready-made programs.'],
          action: 'Use cases',
          path: '/product/use-cases/',
        },
        {
          icon: 'bot',
          title: 'AI agents and agent platforms',
          points: ['Integration through the Model Context Protocol, a JSON-RPC server or a C library.', 'Every call returns a change report in JSON format.', 'Before execution the host receives the paths, network addresses and programs that the agent program affects.'],
          action: 'Nurt for AI agents',
          path: '/product/ai-agents/',
        },
        {
          icon: 'route',
          title: 'Migration from bash and PowerShell',
          points: ['The documentation lists the Nurt equivalents of the commands and constructs of both shells.', 'nurt migrate converts conditions, loops, functions and script parameters.', 'A table of equivalent commands and cheat sheets for each platform.'],
          action: 'Migration',
          path: '/product/migration/',
        },
      ],
    },
  },

  ai: {
    numbers: { eyebrow: 'Resources', title: 'Tool definitions, training data and a benchmark' },
    audiences: {
      eyebrow: 'Audiences',
      title: 'For AI labs and agent platform builders',
      lead: 'Danaco Nurt replaces the set of shell tools available to a model with a single tool. Nurt validates the program, executes it, records the changes in the log and returns a report.',
      panels: [
        {
          icon: 'cpu',
          title: 'For model labs',
          text: 'Resources for teams that train and evaluate models.',
          points: ['The tool definition in eight formats, in English and Polish.', 'Fixed error codes with a location and a proposed fix.', 'Five training packages verified by Nurt and a held-out set of control tasks.', 'Versioned interfaces that remain compatible across releases.'],
          action: 'For model labs',
          path: '/ai/model-labs/',
        },
        {
          icon: 'bot',
          title: 'For agent engines',
          text: 'Resources for builders of agents and agent platforms.',
          points: ['Four integration methods with a uniform request and response format.', 'Sessions, progress notifications and cancellation.', 'Program checks before execution, multi-agent work and remote execution.', 'Integration examples and a GitHub Actions action that installs Nurt.'],
          action: 'For agent engines',
          path: '/ai/agent-engines/',
        },
      ],
    },
    call: {
      eyebrow: 'Call sequence',
      title: 'A tool call in four steps',
      lead: 'The sequence is the same for every integration method.',
      steps: [
        { index: '1', name: 'check', text: 'Nurt parses the program and verifies it against the command definitions. An error returns a code, the location in the program and a proposed fix.', effect: 'no change' },
        { index: '2', name: 'run', text: 'Nurt executes the program. The same program runs on Linux, Windows and macOS.', effect: 'change', change: true },
        { index: '3', name: 'report', text: 'Execution returns a nurt-report/1 report in text, JSON, Markdown or compact format; a large result is paged, and next returns the following page.', effect: 'no change' },
        { index: '4', name: 'undo', text: 'File changes are recorded in the log: history identifies a faulty operation of the model, and undo rolls it back.', effect: 'rollback' },
      ],
    },
    routes: {
      eyebrow: 'Integration',
      title: 'Four integration methods',
      lead: 'Every method takes a nurt-request/1 request and returns a nurt-response/1 response with a nurt-report/1 change report.',
      table: {
        columns: ['Method', 'Started with', 'Use'],
        rows: [
          ['Program call', '`nurt exec "<program>"`', 'the host starts a separate process for each call'],
          ['Model Context Protocol server', '`nurt mcp` or `nurt mcp --http <address>`', 'started by an MCP client; integration requires no custom code'],
          ['JSON-RPC server', '`nurt serve --stdio`', 'platforms with their own agent loop; one process per session or project'],
          ['C library and bindings', '`libnurt`, `nurt.h` and `bindings/`', 'validation and analysis of programs in the host process; bindings for Python, TypeScript, Go, Java and .NET'],
        ],
      },
    },
    data: {
      eyebrow: 'Training and evaluation',
      title: 'Training packages and a task benchmark',
      panels: [
        {
          icon: 'database',
          title: 'Training packages',
          points: ['pairs: 1,457 verified task and program pairs, and 629 rejected programs with their error codes.', 'chat and tool-calls: the verified pairs as conversations, 1,309 for training and 148 for validation.', 'tools: the tool definition in 8 formats and 2 languages.', 'corpus: 251 documents of the documentation and the specification.'],
          action: 'Training packages',
          path: '/ai/training-packages/',
        },
        {
          icon: 'gauge',
          title: 'Task benchmark',
          points: ['nurt-bench compares the performance of AI agents using Danaco Nurt, bash and PowerShell 7.', '720 tasks in 12 domains: 648 public and 72 held out.', 'The result of every task is verified automatically.', 'A protocol and commands for running the evaluation on your own models.'],
          action: 'The benchmark',
          path: '/ai/benchmark/',
        },
      ],
    },
  },

  quality: {
    numbers: { eyebrow: 'Results', title: 'Test results for release 0.1.9' },
    checks: {
      eyebrow: 'Checks',
      title: 'The same checks before every release',
      lead: 'The release check covers formatting and static analysis, the build and the tests of the project on Linux and Windows, the documentation and the dependencies; the workflows of the repository define the same checks, together with macOS and test coverage.',
      action: 'The full map of checks',
      table: {
        columns: ['Check', 'What it verifies', 'Result'],
        rows: [
          ['Unit and integration tests', 'the behaviour of modules and commands against the specification', '20,619 passed (version 0.1.9, Linux, 9 December 2026)'],
          ['Comparison tests with Git', 'the `git.*` commands produce the same repository state as `git`, and their rollback restores the initial state', '778 of 778 agree (version 0.1.9)'],
          ['Clean-system scenarios', 'the release archives on a minimal Debian 13 installation', '19 of 19 Linux scenarios passed, 3 skipped because they need Windows, with the `gnu` archive (version 0.1.9)'],
          ['Code coverage', 'the share of code lines executed by the tests', '80 percent required for the whole project and 90 percent for six critical modules'],
          ['Static analysis and formatting', 'code formatting, compiler and clippy warnings', '`fmt` without changes; `clippy -D warnings` without warnings on Linux (version 0.1.9)'],
          ['Dependency policy', 'licences, sources and known vulnerabilities of third-party libraries', 'passed, no findings (version 0.1.9)'],
          ['Packaging tests', 'the correctness of installers, packages and manifests', '277 tests of the release scripts passed, 1 skipped (version 0.1.9)'],
        ],
      },
    },
    areas: {
      eyebrow: 'Scope',
      title: 'Areas of quality assurance',
      cells: [
        { slug: 'testing', icon: 'flask-conical', title: 'Testing', note: 'Test suites, supported platforms, and acceptance tests on clean systems and special volumes.' },
        { slug: 'conformance', icon: 'check-check', title: 'Conformance', note: 'Comparison with Git, the language specification and the conformance tests of the libraries.' },
        { slug: 'performance', icon: 'gauge', title: 'Performance', note: 'Search and replace performance, the cost of the change log, execution limits and scale tests.' },
        { slug: 'reliability', icon: 'hard-drive', title: 'Reliability', note: 'Guarantees of the change log after a crash and on a full disk, and operations marked as irreversible.' },
        { slug: 'security', icon: 'shield-check', title: 'Security', note: 'The security model, protection of system paths, vulnerability reporting and checks in continuous integration.' },
        { slug: 'supply-chain', icon: 'package-check', title: 'Supply chain and releases', note: 'The dependency policy, the build and signing of releases, and the verification of checksums and signatures.' },
        { slug: 'engineering-standards', icon: 'list-checks', title: 'Engineering standards', note: 'Code standards, the commit convention, licence headers and automated compliance checks.' },
      ],
    },
  },

  architecture: {
    flow: {
      eyebrow: 'Processing',
      title: 'Program execution in nine steps',
      lead: 'Nurt parses the program text, verifies it against the command definitions, builds an execution plan, runs the commands, records the changes in the log and generates a report.',
      action: 'The engine, step by step',
      steps: [
        { index: '0', name: 'parse', text: 'Correction of minor notation errors and parsing of the program text.', effect: 'none' },
        { index: '1', name: 'bind', text: 'Verification of commands, parameters and types against the command definitions.', effect: 'none' },
        { index: '2', name: 'read', text: 'Source and transform commands return records.', effect: 'reads only' },
        { index: '3', name: 'check', text: 'assert conditions checked before any change.', effect: 'none' },
        { index: '4', name: 'plan', text: 'The modifying command determines its set of changes; preview mode ends here.', effect: 'reads only' },
        { index: '5', name: 'apply', text: 'Changes are applied in a log transaction, after copies of the files are saved.', effect: 'change', change: true },
        { index: '5a', name: 'after', text: 'Subsequent commands read the records that describe the changes.', effect: 'none' },
        { index: '6', name: 'verify', text: 'verify runs; a failure rolls the changes back automatically.', effect: 'rollback' },
        { index: '7', name: 'report', text: 'Generation of the change report.', effect: 'none' },
      ],
    },
    entries: {
      eyebrow: 'Interfaces',
      title: 'Five interfaces, one engine',
      lead: 'The interfaces do not implement the language themselves: every request, whatever the interface, is a nurt-request/1 document executed by the same engine.',
      items: [
        { command: 'nurt exec', name: 'Command line program', note: 'The nurt executable and its Rust interface.' },
        { command: 'nurt mcp', name: 'Model Context Protocol server', note: 'MCP tools and resources, and the definitions of the nurt tool.' },
        { command: 'nurt serve', name: 'JSON-RPC server', note: 'The nurt-rpc/1 protocol for platforms with their own agent loop.' },
        { command: 'nurt lsp', name: 'Language server', note: 'Diagnostics, completion and formatting of .nurt files in editors.' },
        { command: 'libnurt', name: 'C library and bindings', note: 'The C ABI, the nurt.h header and bindings for Go, Node.js, .NET, Java and Python.' },
      ],
      core: { name: 'Engine · nurt-core', text: 'Every interface uses the same Engine component of the nurt-core module.' },
    },
    layers: {
      eyebrow: 'Code structure',
      title: 'Architecture layers and modules',
      lead: 'Danaco Nurt is organised as a Cargo workspace. The permitted dependencies between modules (crates) are defined in tables/crate-graph.toml, and an automated test rejects any dependency that the file does not allow.',
      action: 'Every crate with its description',
      table: {
        columns: ['Layer', 'Responsibility', 'Modules'],
        rows: [
          ['Language analysis', 'lexical and syntax analysis of three notation variants, canonical formatting, notation correction, help and migration of shell scripts', '`nurt-syntax` `nurt-correct` `nurt-help` `nurt-migrate`'],
          ['Definitions, validation and planning', 'the registry of command definitions, program validation and execution planning', '`nurt-catalog` `nurt-bind` `nurt-plan`'],
          ['Execution', 'streaming execution of command pipelines', '`nurt-exec`'],
          ['Trash and file system', 'the trash of changes, the management of its space and file system support for each platform', '`nurt-trash` `nurt-space` `nurt-fs`'],
          ['Report', 'the change report model and its output formats', '`nurt-report`'],
          ['Engine and service', 'the Engine component and the background service', '`nurt-core` `nurt-service`'],
          ['Command line program', 'the `nurt` executable and its Rust interface', '`nurt-cli` `nurt`'],
          ['Model Context Protocol server', 'MCP tools and resources, and the definitions of the `nurt` tool', '`nurt-mcp` `nurt-tooldef`'],
          ['Language server', 'diagnostics, completion and formatting of `.nurt` files', '`nurt-langserver`'],
          ['C library and bindings', 'the C ABI and the native Node.js module', '`nurt-ffi` `nurt-node`'],
        ],
      },
    },
  },

  design: {
    idea: {
      eyebrow: 'The idea',
      title: 'Back in silver, forward in gold',
      lead: 'The mark consists of two identical chevrons. The gold chevron is the silver one turned by 180 degrees, so both are one drawing used twice.',
      imageAlt: 'The mark of Danaco Nurt: a silver chevron pointing back and a gold chevron pointing forward.',
      imageCaption: 'Render of the mark, production identity 1.0.0.',
      action: 'The design of Nurt',
      points: [
        { title: 'Silver: a step back', text: 'The left chevron is silver and points back: the undo.' },
        { title: 'Gold: a step forward', text: 'The right chevron is gold and points forward: the change.' },
        { title: 'Spacing', text: 'The gap between the parallel arms of the chevrons is 5.5 units, half the stroke width of 11 units.' },
        { title: 'One angle', text: 'The arms of both chevrons have a slope of 3 : 4 (36.87 degrees); all diagonal lines of the visual identity share this angle.' },
      ],
    },
    colours: {
      eyebrow: 'Colour',
      title: 'A palette of six colours',
      lead: 'Each colour has one assigned use. On graphite, silver has a contrast of 14.9 : 1 and gold 8.1 : 1.',
      action: 'The mark, colour and type',
      swatches: [
        { name: 'Graphite', value: '#0B0C0E', role: 'main ground' },
        { name: 'Silver', value: '#DDE1E6', role: 'step back' },
        { name: 'Gold', value: '#C9A15A', role: 'step forward' },
        { name: 'Ink', value: '#2B2F36', role: 'ink on light' },
        { name: 'Gold deep', value: '#A3722A', role: 'gold on light, marks and lines' },
        { name: 'Paper', value: '#F6F7F8', role: 'light ground' },
      ],
    },
    type: {
      eyebrow: 'Type',
      title: 'Typography',
      lead: 'The name is set in Geist, a geometric sans-serif typeface under the SIL Open Font License: Danaco in weight 400, Nurt in weight 700.',
      mono: 'find "/home/user/app" |> first 5',
      note: 'Geist Mono is the face of the terminal and of code.',
    },
    files: {
      eyebrow: 'Visual identity',
      title: 'From concept to production files',
      panels: [
        { icon: 'eye', title: 'The design of Nurt', text: 'The name, the two-chevron mark, its geometry, typography, backgrounds and the use of the identity in the product.', action: 'Read', path: '/design/overview/' },
        { icon: 'sliders-horizontal', title: 'The mark, colour and type', text: 'The construction of the mark on a grid of 96 by 96 units, the drawings for small sizes, the colour palette with contrast and the type.', action: 'Read', path: '/design/mark-and-colour/' },
        { icon: 'download', title: 'Identity files', text: 'The identity book and the vector and raster files of the mark to download.', action: 'Open', path: '/design/identity/' },
      ],
    },
  },

  project: {
    release: {
      eyebrow: 'Current release',
      title: 'Version 0.1.11',
      version: '0.1.11',
      date: '14 December 2026',
      text: 'erase needs the approval of the call, archive.extract does not overwrite a file by default, each returns the record of every program its iterations ran, and validate: warn reports the syntax errors a change added. The release contains the changes of 0.1.10: PowerShell remoting, the TLS, IPC and permission layers of Node.js and Git repositories in the reftable format. It is the first release with archives for macOS.',
      actions: [
        { label: 'Releases', path: '/project/releases/' },
        { label: 'Current state', path: '/project/status/' },
      ],
              timeline: [
                { label: '2026-12-14', title: 'Version 0.1.11', text: 'The approval of erase, safe extraction of archives, the record of every program of an each, the syntax errors of validate: warn, and the first archives for macOS; with the changes of 0.1.10.' },
                { label: '2026-12-09', title: 'Version 0.1.9', text: 'Recording of the paths that run names outside watch, approval of an irreversible effect, log entries for system administration commands on Linux and the conformance of the sh and bash interpreter.' },
        { label: '2026-12-06', title: 'Version 0.1.8 (released with 0.1.9)', text: 'The operation log and the trash as two stores, nurt setup, git.init, named arguments in expressions, the params argument of the nurt tool and signed merge, rebase and pull.' },
      ],
    },
    numbers: { eyebrow: 'The repository', title: 'The project in numbers' },
    systems: {
      eyebrow: 'Platforms',
      title: 'Linux, Windows and macOS',
      lead: 'nurt on Linux and macOS, nurt.exe on Windows. The executable requires no libraries or runtimes beyond the operating system.',
      table: {
        columns: ['System', 'Architectures', 'Archives of release 0.1.11'],
        rows: [
          ['Linux', 'x86-64, aarch64', 'glibc and static musl'],
          ['Windows', 'x86-64, aarch64', 'MSVC, as an archive and as a setup wizard'],
          ['macOS', 'x86-64, aarch64', 'archive, since 0.1.11'],
        ],
      },
    },
    pages: {
      eyebrow: 'The project',
      title: 'Releases, contribution and licensing',
      groups: [
        { title: 'Releases', slugs: ['releases', 'status', 'versioning'] },
        { title: 'Contribution and support', slugs: ['contributing', 'support'] },
        { title: 'Licence and team', slugs: ['license', 'about'] },
      ],
    },
  },
};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
