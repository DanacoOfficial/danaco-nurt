// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::tests::static_checks::portability_and_headers
// Responsibility:   Static checks of the repository: calls of programs, portability rules, hygiene of the files and the file headers.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
pub(super) fn static_admin_calls_name_approved_programs() {
    let root = workspace_root();
    let call = Regex::new("Call\\s*::\\s*(?:new|owned)\\s*\\(\\s*\"").expect("pattern is valid");
    let admin = Regex::new(
        r"^crates/nurt-sys/src/admin/(clock\.rs|effects\.rs|tool\.rs|firewall/|network/)",
    )
    .expect("pattern is valid");
    let mut findings = Vec::new();
    let mut named = BTreeSet::new();
    for file in production_files(&root)
        .iter()
        .filter(|file| admin.is_match(&file.rel))
    {
        for found in call.find_iter(&file.scanned.code) {
            let Some(program) = file.scanned.literals.get(&(found.end() - 1)).cloned() else {
                continue;
            };
            if !NETWORK_PROGRAMS.contains(&program.as_str()) {
                let line = line_of(&file.scanned.code, found.start());
                findings.push(format!(
                    "{}:{line}: `{program}` is not an approved program",
                    file.rel
                ));
            }
            named.insert(program);
        }
    }
    for program in NETWORK_PROGRAMS {
        if !named.contains(*program) {
            findings.push(format!("approved program `{program}` is not used"));
        }
    }
    assert!(
        findings.is_empty(),
        "the administration module starts only approved programs:\n{}",
        findings.join("\n")
    );
}

#[test]
pub(super) fn static_external_calls_have_stage_spec_external() {
    let root = workspace_root();
    let commands = domain_commands(&root);
    let files = production_files(&root);
    let mut findings = Vec::new();
    for site in &SITES {
        let Some(used) = used_programs(&files, site) else {
            continue;
        };
        for name in site.commands {
            match commands.get(*name) {
                Some(command) => findings.extend(declaration_findings(site, name, command, &used)),
                None => findings.push(format!("{name}: command is missing from the catalog")),
            }
        }
    }
    let approved: BTreeSet<&str> = SITES
        .iter()
        .filter_map(|s| match s.allowed {
            Allowed::Only(names) | Allowed::NamedByCall(names) => Some(names),
            _ => None,
        })
        .flatten()
        .copied()
        .collect();
    for (name, command) in &commands {
        for program in external_programs(command) {
            if !approved.contains(program.as_str()) {
                findings.push(format!(
                    "{name}: declared program `{program}` is not approved"
                ));
            }
        }
    }
    assert!(
        findings.is_empty(),
        "external programs agree with the catalog:\n{}",
        findings.join("\n")
    );
}

/// Files of the crates, the command and group pages and the system tests.
pub(super) fn domain_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for krate in CRATES {
        files.extend(files_under(&root.join("crates").join(krate)));
    }
    let docs = root.join("docs");
    for group in GROUPS {
        files.push(docs.join("groups").join(format!("{group}.md")));
    }
    for name in domain_commands(root).keys() {
        files.push(docs.join("commands").join(format!("{name}.md")));
    }
    files.extend(files_under(&root.join("tests").join("system")));
    files.retain(|p| p.is_file());
    files
}

pub(super) fn producer() -> String {
    let name = ["Dan", "aco"].concat();
    format!("{name} Official | {name} Holding Group Sp. z o.o. All rights reserved.")
}

/// Line of the producer header or footer, permitted to name the producer.
///
/// The lines of the fixed header and of the fixed footer that name the
/// producer are permitted at any position and behind any comment mark (`//`,
/// `#` or a one-line `<!-- -->`); among the first lines of a file the
/// copyright, license and contact lines of other forms are permitted as well.
pub(super) fn is_header_line(index: usize, line: &str) -> bool {
    let name = ["Dan", "aco"].concat();
    let domain = format!("{}-group.pl", name.to_lowercase());
    let contact = format!("support@{domain}");
    let license = format!("see the LICENSE file or https://www.{domain}");
    let content = line
        .trim()
        .trim_start_matches("<!--")
        .trim_end_matches("-->")
        .trim_start_matches("//")
        .trim_start_matches('#')
        .trim();
    let fixed = [
        format!("Use is subject to license terms: {license}"),
        format!("https://github.com/{name}Official | {contact}"),
        format!("Author:           {name} Official"),
        format!("License:          {license}"),
        format!("Support: {contact}"),
    ];
    (content.starts_with("Copyright (c) ") && content.ends_with(&producer()))
        || fixed.iter().any(|text| content == text)
        || (index < HEADER_LINES
            && (line.contains("Copyright (c) ")
                || line.contains("Use is subject to license terms")
                || line.contains(&contact)))
}

/// The line names the producer other than in the product name and in the
/// address of the product repository.
pub(super) fn names_producer_outside_product_name(line: &str) -> bool {
    let name = ["dan", "aco"].concat();
    let lower = line.to_lowercase();
    lower
        .replace(&format!("{name} nurt"), "")
        .replace(&format!("github.com/{name}official/{name}-nurt"), "")
        .contains(&name)
}

/// Polish letters with diacritical marks.
pub(super) const POLISH_LETTERS: [char; 18] = [
    '\u{0104}', '\u{0105}', '\u{0106}', '\u{0107}', '\u{0118}', '\u{0119}', '\u{0141}', '\u{0142}',
    '\u{0143}', '\u{0144}', '\u{00D3}', '\u{00F3}', '\u{015A}', '\u{015B}', '\u{0179}', '\u{017A}',
    '\u{017B}', '\u{017C}',
];

/// Pattern of the portability check with the name of the repository hygiene
/// check whose allow list entries apply to it.
pub(super) struct PortabilityRule {
    pub(super) check: &'static str,
    pub(super) label: &'static str,
    pub(super) pattern: Regex,
}

pub(super) fn portability_rules() -> Vec<PortabilityRule> {
    [
        (
            "work-marker",
            "unfinished-work marker",
            r"\b(?:T[O]DO|F[I]XME|X[X]X|H[A]CK)\b",
        ),
        (
            "process-id",
            "work item identifier",
            r"\b(?:[PDQV]|PD7|DD|LP|TC|TF|TD|TY|SEM-[A-Z]+)-\d+\b|\bU(?:0[1-9]|1[0-6])\b|\bD[1-8]\b",
        ),
        (
            "process-word",
            "design numbering",
            r"\b[A-S]\d?\.\d+(?:\.\d+)*[a-z]?\b",
        ),
        (
            "process-word",
            "design reference",
            r"(?i)\b(?:design d[o]cument|propos[a]l-v\d|decis[i]ons\.md|open-it[e]ms)\b",
        ),
        (
            "external-pattern",
            "build environment",
            r"(?i)\b(?:kvm-g[r]a\d*|g[r]a2|build-e[n]v)\b",
        ),
    ]
    .into_iter()
    .map(|(check, label, pattern)| PortabilityRule {
        check,
        label,
        pattern: Regex::new(pattern).expect("pattern is valid"),
    })
    .collect()
}

/// Parts of the default Homebrew prefix on Linux, assembled so that this file
/// does not contain the prefix.
pub(super) const HOMEBREW_LINUX_PREFIX_PARTS: [&str; 2] = ["/home/", "linuxbrew/.linuxbrew"];

/// The default Homebrew prefix on Linux is product data, not the home
/// directory of an account, and is exempt from the home directory check.
pub(super) fn homebrew_linux_prefix() -> String {
    HOMEBREW_LINUX_PREFIX_PARTS.concat()
}

/// Home directories other than the placeholder account `user`.
pub(super) fn foreign_home_directories(line: &str) -> Vec<String> {
    let pattern = Regex::new(r"(?:/home/|/Users/|[A-Za-z]:[\\/]+Users[\\/]+)([A-Za-z0-9._-]+)")
        .expect("home pattern is valid");
    let line = line.replace(&homebrew_linux_prefix(), "");
    pattern
        .captures_iter(&line)
        .filter(|c| c[1].trim_end_matches('.') != "user")
        .map(|c| c[0].to_owned())
        .collect()
}

/// Findings of one line as pairs of hygiene check and description.
pub(super) fn line_findings(
    rules: &[PortabilityRule],
    index: usize,
    line: &str,
) -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    if !is_header_line(index, line) && names_producer_outside_product_name(line) {
        found.push(("external-pattern", "producer name".to_owned()));
    }
    if line.chars().any(|c| POLISH_LETTERS.contains(&c)) {
        found.push(("polish-text", "Polish text".to_owned()));
    }
    for rule in rules {
        if let Some(m) = rule.pattern.find(line) {
            found.push((rule.check, format!("{}: {}", rule.label, m.as_str())));
        }
    }
    for home in foreign_home_directories(line) {
        found.push(("user-path", format!("home directory: {home}")));
    }
    found
}

/// Groups of the repository hygiene checks used by these tests.
pub(super) fn hygiene_group(check: &str) -> &'static str {
    match check {
        "producer-header" | "spdx-line" => "headers",
        _ => "content",
    }
}

/// Shell pattern match in which `*` also matches `/`.
pub(super) fn glob_matches(pattern: &[u8], text: &[u8]) -> bool {
    match (pattern.split_first(), text.split_first()) {
        (None, None) => true,
        (Some((b'*', rest)), _) => {
            glob_matches(rest, text) || (!text.is_empty() && glob_matches(pattern, &text[1..]))
        }
        (Some((b'?', rest)), Some((_, tail))) => glob_matches(rest, tail),
        (Some((p, rest)), Some((t, tail))) if p == t => glob_matches(rest, tail),
        _ => false,
    }
}

/// Entries `<check> <glob>` of the allow list of the repository hygiene check.
pub(super) fn hygiene_allow_list(root: &Path) -> Vec<(String, String)> {
    let text = read_text(&root.join("tools/ci/hygiene-allow.txt")).unwrap_or_default();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once(char::is_whitespace))
        .map(|(check, glob)| (check.to_owned(), glob.trim().to_owned()))
        .collect()
}

pub(super) fn is_allowed(allow: &[(String, String)], check: &str, rel: &str) -> bool {
    allow.iter().any(|(entry, glob)| {
        (entry == check || entry == hygiene_group(check) || entry == "*")
            && glob_matches(glob.as_bytes(), rel.as_bytes())
    })
}

#[test]
pub(super) fn portability_no_forbidden_strings_in_d7_files() {
    let root = workspace_root();
    let rules = portability_rules();
    let allow = hygiene_allow_list(&root);
    let mut findings = Vec::new();
    for path in domain_files(&root) {
        let Some(text) = read_text(&path) else {
            continue;
        };
        let rel = relative(&root, &path);
        for (index, line) in text.lines().enumerate() {
            for (check, finding) in line_findings(&rules, index, line) {
                if !is_allowed(&allow, check, &rel) {
                    findings.push(format!("{rel}:{}: {finding}", index + 1));
                }
            }
        }
    }
    assert!(
        findings.is_empty(),
        "files contain no environment, process or design references:\n{}",
        findings.join("\n")
    );
}

/// Formats whose files carry the producer header.
pub(super) const HEADER_FORMATS: [&str; 9] =
    ["rs", "toml", "sh", "bash", "ps1", "py", "yml", "yaml", "md"];

#[test]
pub(super) fn portability_license_headers_present() {
    let root = workspace_root();
    let copyright = Regex::new(&format!(
        r"Copyright \(c\) \d{{4}} {}",
        regex::escape(&producer())
    ))
    .expect("copyright pattern is valid");
    let identifier = ["SPDX-License-", "Identifier"].concat();
    let allow = hygiene_allow_list(&root);
    let mut findings = Vec::new();
    for path in domain_files(&root) {
        if !has_extension(&path, &HEADER_FORMATS) {
            continue;
        }
        let Some(text) = read_text(&path) else {
            continue;
        };
        let rel = relative(&root, &path);
        let has_header = text
            .lines()
            .take(HEADER_LINES)
            .any(|l| copyright.is_match(l));
        if !has_header && !is_allowed(&allow, "producer-header", &rel) {
            findings.push(format!("{rel}: producer header is missing"));
        }
        if text.contains(&identifier) && !is_allowed(&allow, "spdx-line", &rel) {
            findings.push(format!("{rel}: per-file license identifier"));
        }
    }
    assert!(
        findings.is_empty(),
        "source files start with the producer header:\n{}",
        findings.join("\n")
    );
}

/// Directories whose files are test data and carry no header.
pub(super) const DATA_DIRECTORIES: [&str; 9] = [
    "golden",
    "fixtures",
    "corpus",
    "testdata",
    "data",
    "snapshots",
    "conformance",
    "third_party",
    "node_modules",
];

/// Comment marks of the descriptive comment that follows a header, longest
/// first.
pub(super) const DESCRIPTION_MARKS: [&str; 4] = ["//!", "///", "#", ";"];

/// Text of a comment line without its mark; `None` for other lines.
pub(super) fn comment_text(line: &str) -> Option<&str> {
    let line = line.trim();
    for mark in ["//!", "///", "//", "#", ";", "<!--", "/*", "*"] {
        if let Some(rest) = line.strip_prefix(mark) {
            let rest = rest.trim();
            let rest = rest.strip_suffix("-->").unwrap_or(rest);
            let rest = rest.strip_suffix("*/").unwrap_or(rest);
            return Some(rest.trim());
        }
    }
    None
}

/// Responsibility field of the header with the index of its line.
pub(super) fn header_responsibility(text: &str) -> Option<(usize, String)> {
    text.lines()
        .take(HEADER_LINES)
        .enumerate()
        .find_map(|(index, line)| {
            let field = comment_text(line)?.strip_prefix("Responsibility:")?;
            Some((index, field.trim().to_owned()))
        })
}

/// Lines, without their marks, of the first descriptive comment paragraph
/// that follows the header.
///
/// In Rust sources it is the first paragraph of the inner documentation or,
/// failing that, of the first item documentation; in other files it is the
/// first comment paragraph after the header block.
pub(super) fn description_paragraph(text: &str, responsibility_line: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let rust = lines
        .get(responsibility_line)
        .is_some_and(|l| l.trim_start().starts_with("//"));
    let start = if rust {
        ["//!", "///"].iter().find_map(|mark| {
            lines
                .iter()
                .position(|l| l.trim_start().starts_with(mark))
                .map(|index| (index, *mark))
        })
    } else {
        let mark = lines[responsibility_line]
            .trim_start()
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default();
        let mark = DESCRIPTION_MARKS.iter().find(|m| **m == mark);
        mark.and_then(|mark| {
            let after_header = (responsibility_line + 1..lines.len()).find(|&i| {
                comment_text(lines[i]).is_none_or(|t| {
                    !["Dependencies:", "Author:", "Version:", "License:"]
                        .iter()
                        .any(|field| t.starts_with(field))
                })
            })?;
            (after_header..lines.len())
                .find(|&i| {
                    lines[i].trim_start().starts_with(*mark)
                        && comment_text(lines[i]).is_some_and(|t| !t.is_empty())
                })
                .map(|index| (index, *mark))
        })
    };
    let Some((first, mark)) = start else {
        return Vec::new();
    };
    lines[first..]
        .iter()
        .map_while(|l| {
            let l = l.trim_start();
            let rest = l.strip_prefix(mark)?.trim();
            (!rest.is_empty() && !rest.contains("Copyright (c)")).then(|| rest.to_owned())
        })
        .collect()
}

/// Finding for a Responsibility field that stops where the sentence of the
/// description continues in the next line.
///
/// Such a field is the first line of a wrapped paragraph without its closing
/// punctuation, followed by a full stop.
pub(super) fn truncated_responsibility(text: &str) -> Option<String> {
    let (index, field) = header_responsibility(text)?;
    let paragraph = description_paragraph(text, index);
    if paragraph.len() < 2 {
        return None;
    }
    let first = paragraph[0].as_str();
    if first.ends_with(['.', ':', '!', '?']) {
        return None;
    }
    let cut = format!("{}.", first.trim_end_matches([',', ';']));
    (field == cut).then_some(field)
}

/// Finding for an executable file without an extension that lacks the
/// producer header.
pub(super) fn shebang_without_header(rel: &str, text: &str, copyright: &Regex) -> Option<String> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if name.contains('.') || !text.starts_with("#!") {
        return None;
    }
    let has_header = text
        .lines()
        .take(HEADER_LINES)
        .any(|l| copyright.is_match(l));
    (!has_header).then(|| format!("{rel}: executable file without the producer header"))
}

/// Text files of the workspace outside build output and test data, with
/// their paths relative to the workspace root.
pub(super) fn repository_text_files(root: &Path) -> Vec<(String, String)> {
    files_under(root)
        .into_iter()
        .map(|path| relative(root, &path))
        .filter(|rel| !rel.split('/').any(|part| DATA_DIRECTORIES.contains(&part)))
        .filter_map(|rel| read_text(&root.join(&rel)).map(|text| (rel, text)))
        .collect()
}

#[test]
pub(super) fn headers_responsibility_is_not_truncated() {
    let root = workspace_root();
    let findings: Vec<String> = repository_text_files(&root)
        .iter()
        .filter_map(|(rel, text)| {
            truncated_responsibility(text).map(|field| format!("{rel}: {field}"))
        })
        .collect();
    assert!(
        findings.is_empty(),
        "the Responsibility field of a header is a whole sentence:\n{}",
        findings.join("\n")
    );
}

#[test]
pub(super) fn headers_present_in_executable_files_without_extension() {
    let root = workspace_root();
    let copyright = Regex::new(&format!(
        r"Copyright \(c\) \d{{4}} {}",
        regex::escape(&producer())
    ))
    .expect("copyright pattern is valid");
    let allow = hygiene_allow_list(&root);
    let findings: Vec<String> = repository_text_files(&root)
        .iter()
        .filter(|(rel, _)| !is_allowed(&allow, "producer-header", rel))
        .filter_map(|(rel, text)| shebang_without_header(rel, text, &copyright))
        .collect();
    assert!(
        findings.is_empty(),
        "executable files without an extension start with the producer header:\n{}",
        findings.join("\n")
    );
}

#[test]
pub(super) fn truncated_responsibility_is_detected_in_every_comment_syntax() {
    let rust = concat!(
        "// Module:           a\n",
        "// Responsibility:   Whole-stream decompression and the names of.\n",
        "// Dependencies:     none\n",
        "\n",
        "//! Whole-stream decompression and the names of\n",
        "//! decompressed files.\n",
    );
    assert!(truncated_responsibility(rust).is_some());
    let by_comma = rust
        .replace("names of.", "names.")
        .replace("names of\n", "names,\n");
    assert!(truncated_responsibility(&by_comma).is_some());
    let item = concat!(
        "// Responsibility:   Offsets of line starts in a text, for converting byte offsets to lines and.\n",
        "\n",
        "use a::b;\n",
        "\n",
        "/// Offsets of line starts in a text, for converting byte offsets to lines and\n",
        "/// columns.\n",
    );
    assert!(truncated_responsibility(item).is_some());
    let script = concat!(
        "#!/bin/sh\n",
        "# Module:           a.sh\n",
        "# Responsibility:   Installs the packages of a directory and checks the.\n",
        "# Dependencies:     none\n",
        "# Author:           a\n",
        "# Version:          0.1.1, 2026-11-27\n",
        "# License:          none\n",
        "\n",
        "# Installs the packages of a directory and checks the\n",
        "# result.\n",
    );
    assert!(truncated_responsibility(script).is_some());
}

#[test]
pub(super) fn whole_responsibility_sentences_are_accepted() {
    let shortened = concat!(
        "// Responsibility:   Whole-stream decompression.\n",
        "\n",
        "//! Whole-stream decompression and the names of\n",
        "//! decompressed files.\n",
    );
    assert!(truncated_responsibility(shortened).is_none());
    let colon = concat!(
        "// Responsibility:   Behaviour of the program.\n",
        "\n",
        "//! Behaviour of the program:\n",
        "//! positions and revisions.\n",
    );
    assert!(truncated_responsibility(colon).is_none());
    let single = concat!(
        "// Responsibility:   One line only.\n",
        "\n",
        "//! One line only.\n",
    );
    assert!(truncated_responsibility(single).is_none());
    assert!(truncated_responsibility("no header\n").is_none());
}

#[test]
pub(super) fn executable_files_without_extension_require_the_header() {
    let copyright = Regex::new(&format!(
        r"Copyright \(c\) \d{{4}} {}",
        regex::escape(&producer())
    ))
    .expect("copyright pattern is valid");
    let bare = "#!/bin/sh\nexec true\n";
    let headed = format!(
        "#!/bin/sh\n# Copyright (c) 2026 {}\nexec true\n",
        producer()
    );
    assert!(shebang_without_header("tools/run", bare, &copyright).is_some());
    assert!(shebang_without_header("tools/run", &headed, &copyright).is_none());
    assert!(shebang_without_header("tools/run.sh", bare, &copyright).is_none());
    assert!(shebang_without_header("tools/run", "plain text\n", &copyright).is_none());
}

/// Configuration, error and catalog sources that define keys and codes.
pub(super) fn policy_sources(root: &Path) -> Vec<PathBuf> {
    let mut files = vec![
        root.join("spec/configuration.md"),
        root.join("spec/errors.md"),
        root.join("spec/schemas/nurt-config-1.schema.json"),
        root.join("crates/nurt-contracts/src/config.rs"),
        root.join("crates/nurt-contracts/src/error.rs"),
    ];
    for group in GROUPS {
        files.push(root.join("catalog").join(format!("{group}.toml")));
    }
    for krate in CRATES {
        files.extend(files_under(&root.join("crates").join(krate).join("src")));
    }
    files
}

#[test]
pub(super) fn cfg_no_policy_keys() {
    let root = workspace_root();
    let pattern = Regex::new(concat!(
        r"(?i)ss[r]f|(?:allow|block)_?priv[a]te",
        r"|(?:allow(?:ed)?|block(?:ed)?|den(?:y|ied))_?hosts?\b",
        r"|\bhosts?_?(?:allow|block|deny)|\b(?:allow|block|deny)_?list",
    ))
    .expect("policy pattern is valid");
    let mut findings = Vec::new();
    for path in policy_sources(&root) {
        let text = read_text(&path).unwrap_or_else(|| panic!("{} is readable", path.display()));
        let rel = relative(&root, &path);
        for (index, line) in text.lines().enumerate() {
            if let Some(m) = pattern.find(line) {
                findings.push(format!("{rel}:{}: {}", index + 1, m.as_str()));
            }
        }
    }
    assert!(
        findings.is_empty(),
        "configuration, catalog and code define no network policy:\n{}",
        findings.join("\n")
    );
}

#[test]
pub(super) fn scanner_removes_comments_and_keeps_literals() {
    let source = concat!(
        "// Command::new(\"sh\")\n",
        "/* outer /* inner */ Stdio */ let a = \"launchctl\";\n",
        "let q = '\"'; fn f<'a>(x: &'a str) {}\n",
        "let r = r#\"say \"hi\"\"#; let b = b\"bytes\";\n",
    );
    let scanned = scan(source);
    assert!(!scanned.code.contains("Command"));
    assert!(!scanned.code.contains("Stdio"));
    assert!(scanned.code.contains("<'a>"));
    assert_eq!(scanned.code.lines().count(), source.lines().count());
    let values: Vec<&str> = scanned.literals.values().map(String::as_str).collect();
    assert_eq!(values, ["launchctl", "say \"hi\"", "bytes"]);
}

#[test]
pub(super) fn scanner_drops_items_compiled_only_for_tests() {
    let source = concat!(
        "fn run() {}\n",
        "#[cfg(test)]\n#[allow(dead_code)]\nmod tests { fn f() { Command::new(\"x\"); } }\n",
        "#[cfg(test)]\nmod fixtures;\n",
    );
    let scanned = scan(source);
    assert!(scanned.code.contains("fn run"));
    assert!(!scanned.code.contains("Command"));
    assert!(scanned.literals.is_empty());
    assert_eq!(scanned.test_modules, ["fixtures"]);
}

#[test]
pub(super) fn exec_sites_resolve_programs_through_constants() {
    let source = concat!(
        "const TOOL: &str = \"launchctl\";\n",
        "fn a() { ProgramSpec::new(TOOL, vec![], cwd); }\n",
        "fn b() { ServiceSpawnSpec { program: String::from(\"brew\"), args } }\n",
        "fn c(p: &str) { ProgramSpec::new(p.to_owned(), vec![], cwd); }\n",
    );
    let sites = exec_sites(&scan(source));
    let programs: Vec<Option<ProgramName>> = sites.into_iter().map(|s| s.program).collect();
    assert_eq!(
        programs,
        [
            Some(ProgramName::Literal("launchctl".to_owned())),
            Some(ProgramName::Literal("brew".to_owned())),
            Some(ProgramName::Dynamic("p.to_owned()".to_owned())),
        ]
    );
}

#[test]
pub(super) fn site_rules_reject_programs_outside_the_site() {
    let exec = |program: ProgramName| ExecSite {
        line: 1,
        construct: "ProgramSpec::new(".to_owned(),
        program: Some(program),
    };
    let launchd = &SITES[0];
    let help = &SITES[5];
    let rel = launchd.path;
    assert!(
        program_findings(
            launchd,
            rel,
            &exec(ProgramName::Literal("launchctl".to_owned()))
        )
        .is_none()
    );
    assert!(program_findings(launchd, rel, &exec(ProgramName::Literal("sh".to_owned()))).is_some());
    assert!(
        program_findings(launchd, rel, &exec(ProgramName::Dynamic("name".to_owned()))).is_some()
    );
    assert!(program_findings(help, rel, &exec(ProgramName::Dynamic("path".to_owned()))).is_none());
    assert!(program_findings(help, rel, &exec(ProgramName::Literal("man".to_owned()))).is_some());
    assert!(
        program_findings(
            launchd,
            rel,
            &exec(ProgramName::Literal("/bin/launchctl".to_owned()))
        )
        .is_none()
    );
    assert!(
        program_findings(
            launchd,
            rel,
            &exec(ProgramName::Literal("/bin/sh".to_owned()))
        )
        .is_some()
    );
    assert_eq!(
        site_for("crates/nurt-sys/src/services/macos/plist.rs").map(|s| s.path),
        Some(launchd.path)
    );
    assert!(site_for("crates/nurt-sys/src/services/linux.rs").is_none());
}

#[test]
pub(super) fn allow_list_entries_apply_by_check_group_and_glob() {
    assert!(glob_matches(
        b"crates/*/data/*.toml",
        b"crates/a/data/b/c.toml"
    ));
    assert!(!glob_matches(b"crates/*.rs", b"crates/a.toml"));
    let allow = [("content".to_owned(), "docs/*".to_owned())];
    assert!(is_allowed(&allow, "polish-text", "docs/a.md"));
    assert!(!is_allowed(&allow, "producer-header", "docs/a.md"));
    assert!(!is_allowed(&allow, "polish-text", "crates/a.rs"));
}

#[test]
pub(super) fn version_option_with_a_value_is_not_a_probe() {
    let source = concat!(
        "fn a(v: &str) { args.extend([\"--version\".to_owned(), v.to_owned()]); }\n",
        "fn b(v: &str) { args.extend([\"--version\", v]); }\n",
        "fn c() { ProgramSpec::new(\"tool\", vec![\"--version\".into()], cwd); }\n",
        "fn d() { run(&[\"--version\"]); }\n",
    );
    let scanned = scan(source);
    let probes: Vec<usize> = scanned
        .literals
        .iter()
        .filter(|(offset, value)| is_version_probe(&scanned, **offset, value))
        .map(|(offset, _)| line_of(&scanned.code, *offset))
        .collect();
    assert_eq!(probes, [3, 4]);
}

#[test]
pub(super) fn delegated_runs_require_specs_from_the_site_builder() {
    let file = |source: &str| ProductionFile {
        rel: DELEGATIONS[0].path.to_owned(),
        scanned: scan(source),
    };
    let built = file(concat!(
        "let spec = exec::program_spec(call, &defaults, cwd, timeout);\n",
        "let outcome = process.run_program(&spec, ctx.cancel());\n",
    ));
    assert!(runs_delegated_specs(&built));
    let own = file(concat!(
        "let spec = ProgramSpec::new(name, args, cwd);\n",
        "let outcome = process.run_program(&spec, ctx.cancel());\n",
    ));
    assert!(!runs_delegated_specs(&own));
    let elsewhere = ProductionFile {
        rel: "crates/nurt-sys/src/host/mod.rs".to_owned(),
        scanned: built.scanned,
    };
    assert!(!runs_delegated_specs(&elsewhere));
}

/// Systems of the cross-system matrix.
pub(super) const SYSTEMS: [&str; 3] = ["linux", "windows", "macos"];

/// Number of commands in the catalog groups of [`GROUPS`].
pub(super) const COMMAND_COUNT: usize = 72;

/// Levels of a matrix case: a test on synthetic data or doubles, a test on
/// the running system, a comparison with a system program, and the
/// `E_OS_ONLY` error on a system without the command.
pub(super) const LEVELS: [&str; 4] = ["native", "system", "differential", "os_only"];

/// End-to-end scenarios that the matrix assigns to tests.
pub(super) const SCENARIOS: [&str; 15] = [
    "e2e_linux_cron_restart",
    "e2e_linux_schedule_every_30s_10min_with_service_restart",
    "e2e_linux_logs_unit_matches_journalctl_json",
    "e2e_linux_user_mode_linger_survives_logout",
    "e2e_windows_test_service_lifecycle",
    "e2e_windows_registry_write_remove_undo",
    "e2e_windows_logs_scm_event",
    "e2e_macos_launch_agent_lifecycle",
    "e2e_macos_logs_subsystem_filter",
    "parity_tc_real_service_subset",
    "parity_tf_td_system_subset",
    "parity_ty_01_04",
    "e2e_os_only_on_foreign_systems",
    "service_system_mode_on_three_systems",
    "windows_user_mode_task_scheduler",
];

/// Run scripts of the matrix suites.
pub(super) const RUN_SCRIPTS: [&str; 3] = ["run-linux.sh", "run-windows.ps1", "run-macos.sh"];

pub(super) fn matrix_dir(root: &Path) -> PathBuf {
    root.join("tests").join("system").join("platforms")
}

pub(super) fn matrix(root: &Path) -> toml::Table {
    read_text(&matrix_dir(root).join("matrix.toml"))
        .expect("the matrix is readable")
        .parse()
        .expect("the matrix is valid TOML")
}

pub(super) fn tables<'a>(table: &'a toml::Table, key: &str) -> Vec<&'a toml::Table> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_table)
        .collect()
}

pub(super) fn strings(table: &toml::Table, key: &str) -> Vec<String> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// Names of the functions defined in the Rust files of each crate of
/// [`CRATES`], including the test targets below `tests/system`.
pub(super) fn test_index(root: &Path) -> BTreeMap<&'static str, BTreeSet<String>> {
    let function = Regex::new(r"\bfn\s+([a-z][a-z0-9_]*)\s*[(<]").expect("pattern is valid");
    let names_in = |files: Vec<PathBuf>| {
        let mut names = BTreeSet::new();
        for path in files.iter().filter(|p| has_extension(p, &["rs"])) {
            if let Some(text) = read_text(path) {
                names.extend(function.captures_iter(&text).map(|c| c[1].to_owned()));
            }
        }
        names
    };
    let shared = names_in(files_under(&root.join("tests").join("system")));
    CRATES
        .iter()
        .map(|krate| {
            let mut names = names_in(files_under(&root.join("crates").join(krate)));
            names.extend(shared.iter().cloned());
            (*krate, names)
        })
        .collect()
}

/// Findings of one test reference `{ crate, test }` of the matrix.
pub(super) fn reference_findings(
    index: &BTreeMap<&'static str, BTreeSet<String>>,
    owner: &str,
    reference: &toml::Table,
) -> Option<String> {
    let krate = string_field(reference, "crate").unwrap_or_default();
    let test = string_field(reference, "test").unwrap_or_default();
    match index.get(krate) {
        None => Some(format!(
            "{owner}: crate `{krate}` is not a crate of the matrix"
        )),
        Some(names) if !names.contains(test) => Some(format!(
            "{owner}: test `{test}` does not exist in `{krate}`"
        )),
        Some(_) => None,
    }
}

/// Findings of one case of the matrix.
pub(super) fn case_findings(
    index: &BTreeMap<&'static str, BTreeSet<String>>,
    commands: &BTreeMap<String, toml::Table>,
    case: &toml::Table,
) -> Vec<String> {
    let command = string_field(case, "command").unwrap_or_default();
    let level = string_field(case, "level").unwrap_or_default();
    let owner = format!("case {command}/{level}");
    let mut findings = Vec::new();
    if !commands.contains_key(command) {
        findings.push(format!("{owner}: command is not in the catalog"));
    }
    if !LEVELS.contains(&level) {
        findings.push(format!("{owner}: unknown level"));
    }
    let systems = strings(case, "systems");
    if systems.is_empty() || systems.iter().any(|s| !SYSTEMS.contains(&s.as_str())) {
        findings.push(format!("{owner}: systems must be a subset of {SYSTEMS:?}"));
    }
    let needs_condition = matches!(level, "system" | "differential");
    if needs_condition && string_field(case, "requires").is_none_or(str::is_empty) {
        findings.push(format!("{owner}: the precondition is not described"));
    }
    findings.extend(reference_findings(index, &owner, case));
    findings
}

/// Findings of the coverage of one command on every system.
pub(super) fn coverage_findings(
    name: &str,
    command: &toml::Table,
    cases: &[&toml::Table],
) -> Vec<String> {
    let mut supported = strings(command, "os");
    if supported.is_empty() {
        supported = SYSTEMS.iter().map(|s| (*s).to_owned()).collect();
    }
    let mut findings = Vec::new();
    for system in SYSTEMS {
        let levels: Vec<&str> = cases
            .iter()
            .filter(|c| string_field(c, "command") == Some(name))
            .filter(|c| strings(c, "systems").iter().any(|s| s == system))
            .filter_map(|c| string_field(c, "level"))
            .collect();
        if supported.iter().any(|s| s == system) {
            if !levels.iter().any(|l| *l != "os_only") {
                findings.push(format!("{name}: no case on {system}"));
            }
        } else if !levels.contains(&"os_only") {
            findings.push(format!("{name}: no `E_OS_ONLY` case on {system}"));
        }
    }
    findings
}

#[test]
pub(super) fn matrix_covers_all_72_commands() {
    let root = workspace_root();
    let commands = domain_commands(&root);
    assert_eq!(
        commands.len(),
        COMMAND_COUNT,
        "the catalog groups define {COMMAND_COUNT} commands"
    );
    let matrix = matrix(&root);
    let cases = tables(&matrix, "case");
    let index = test_index(&root);
    let mut findings = Vec::new();
    for case in &cases {
        findings.extend(case_findings(&index, &commands, case));
    }
    for (name, command) in &commands {
        findings.extend(coverage_findings(name, command, &cases));
    }
    assert!(
        findings.is_empty(),
        "every command has a case on every system:\n{}",
        findings.join("\n")
    );
}

#[test]
pub(super) fn matrix_scenarios_name_existing_tests() {
    let root = workspace_root();
    let matrix = matrix(&root);
    let index = test_index(&root);
    let scenarios = tables(&matrix, "scenario");
    let mut findings = Vec::new();
    for name in SCENARIOS {
        let Some(scenario) = scenarios
            .iter()
            .find(|s| string_field(s, "name") == Some(name))
        else {
            findings.push(format!("scenario {name}: missing from the matrix"));
            continue;
        };
        let tests = tables(scenario, "tests");
        let gap = string_field(scenario, "gap").unwrap_or_default();
        if tests.is_empty() && gap.is_empty() {
            findings.push(format!("scenario {name}: neither tests nor a gap"));
        }
        let owner = format!("scenario {name}");
        findings.extend(
            tests
                .iter()
                .filter_map(|t| reference_findings(&index, &owner, t)),
        );
    }
    assert!(
        findings.is_empty(),
        "the scenarios of the matrix name existing tests:\n{}",
        findings.join("\n")
    );
}

#[test]
pub(super) fn matrix_suites_match_the_run_scripts() {
    let root = workspace_root();
    let matrix = matrix(&root);
    let suites = tables(&matrix, "suite");
    assert!(!suites.is_empty(), "the matrix defines suites");
    let mut findings = Vec::new();
    for script in RUN_SCRIPTS {
        let path = matrix_dir(&root).join(script);
        let Some(text) = read_text(&path) else {
            findings.push(format!("{script}: missing"));
            continue;
        };
        for suite in &suites {
            let name = string_field(suite, "name").unwrap_or_default();
            let arguments = string_field(suite, "test_arguments").unwrap_or_default();
            if !text.contains(&format!("{name})")) && !text.contains(&format!("'{name}'")) {
                findings.push(format!("{script}: suite `{name}` is not handled"));
            }
            if !arguments.is_empty() && !text.contains(arguments) {
                findings.push(format!(
                    "{script}: suite `{name}` does not pass `{arguments}`"
                ));
            }
        }
        for krate in CRATES {
            if !text.contains(krate) {
                findings.push(format!("{script}: crate `{krate}` is not tested"));
            }
        }
    }
    assert!(
        findings.is_empty(),
        "the run scripts implement the suites of the matrix:\n{}",
        findings.join("\n")
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
