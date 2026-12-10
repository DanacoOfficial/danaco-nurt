// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-js-test262::metadata
// Responsibility:   The YAML front matter of a test262 test: flags, includes, features and the negative expectation.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The metadata of a test.
//!
//! A test of test262 starts its metadata with `/*---` and ends it with
//! `---*/`. The block is YAML; the runner reads the keys it uses, in the forms
//! that test262 writes them: `flags: [a, b]`, `includes: [x.js]`,
//! `features: [y]` (also as `- item` lists on the following lines) and
//! `negative:` with the indented keys `phase:` and `type:`.

/// The phase in which a negative test expects its error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// While parsing the test.
    Parse,
    /// While resolving the modules of the test.
    Resolution,
    /// While running the test.
    Runtime,
}

/// The expectation of a negative test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Negative {
    /// The phase of the error.
    pub phase: Phase,
    /// The constructor name of the error (`SyntaxError`).
    pub error_type: String,
}

/// The metadata of a test.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    /// `flags`: `onlyStrict`, `noStrict`, `module`, `raw`, `async`, `generated`, `CanBlockIsFalse`, `CanBlockIsTrue`, `non-deterministic`.
    pub flags: Vec<String>,
    /// `includes`: harness files beyond `assert.js` and `sta.js`.
    pub includes: Vec<String>,
    /// `features`: the language features the test needs.
    pub features: Vec<String>,
    /// `negative`: the expected error.
    pub negative: Option<Negative>,
}

impl Metadata {
    /// Whether the test has the flag `flag`.
    #[must_use]
    pub fn has_flag(&self, flag: &str) -> bool {
        self.flags.iter().any(|item| item == flag)
    }
}

/// Parses the inline list of the metadata value.
fn inline_list(value: &str) -> Option<Vec<String>> {
    let inner = value.trim().strip_prefix('[')?.strip_suffix(']')?;
    Some(
        inner
            .split(',')
            .map(|item| item.trim().trim_matches(['\'', '"']).to_owned())
            .filter(|item| !item.is_empty())
            .collect(),
    )
}

/// Reads the metadata of the test source `source`; a source without the
/// block has empty metadata.
#[must_use]
pub fn parse(source: &str) -> Metadata {
    let mut metadata = Metadata::default();
    let Some(start) = source.find("/*---") else {
        return metadata;
    };
    let Some(length) = source[start..].find("---*/") else {
        return metadata;
    };
    let block = &source[start + 5..start + length];
    let mut current: Option<&str> = None;
    let mut phase: Option<Phase> = None;
    let mut error_type: Option<String> = None;
    for line in block.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if let Some(item) = trimmed.strip_prefix("- ")
            && indented
        {
            let item = item.trim().trim_matches(['\'', '"']).to_owned();
            match current {
                Some("flags") => metadata.flags.push(item),
                Some("includes") => metadata.includes.push(item),
                Some("features") => metadata.features.push(item),
                _ => {}
            }
            continue;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if indented && current == Some("negative") {
            match key {
                "phase" => {
                    phase = match value {
                        "parse" | "early" => Some(Phase::Parse),
                        "resolution" => Some(Phase::Resolution),
                        "runtime" => Some(Phase::Runtime),
                        _ => None,
                    };
                }
                "type" => error_type = Some(value.to_owned()),
                _ => {}
            }
            continue;
        }
        if indented {
            continue;
        }
        current = match key {
            "flags" | "includes" | "features" | "negative" => Some(key),
            _ => None,
        };
        if let Some(list) = inline_list(value) {
            match key {
                "flags" => metadata.flags = list,
                "includes" => metadata.includes = list,
                "features" => metadata.features = list,
                _ => {}
            }
        }
    }
    if let (Some(phase), Some(error_type)) = (phase, error_type) {
        metadata.negative = Some(Negative { phase, error_type });
    }
    metadata
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: inline and block lists are read.
    #[test]
    fn inline_and_block_lists_are_read() {
        let source = "/*---\nesid: sec-x\ndescription: >\n  text: with colon\nflags: [onlyStrict, async]\nincludes:\n  - compareArray.js\n  - propertyHelper.js\nfeatures: [Symbol.iterator]\n---*/\ncode();\n";
        let metadata = parse(source);
        assert_eq!(metadata.flags, ["onlyStrict", "async"]);
        assert_eq!(metadata.includes, ["compareArray.js", "propertyHelper.js"]);
        assert_eq!(metadata.features, ["Symbol.iterator"]);
        assert!(metadata.has_flag("async"));
        assert!(metadata.negative.is_none());
    }

    /// Covers the case: negative tests have a phase and a type.
    #[test]
    fn negative_tests_have_a_phase_and_a_type() {
        let source = "/*---\nnegative:\n  phase: parse\n  type: SyntaxError\nflags: [module]\n---*/\n$DONOTEVALUATE();\n";
        let metadata = parse(source);
        assert_eq!(
            metadata.negative,
            Some(Negative {
                phase: Phase::Parse,
                error_type: "SyntaxError".to_owned()
            })
        );
        assert!(metadata.has_flag("module"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
