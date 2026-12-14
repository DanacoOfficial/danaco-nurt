// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::parser::heredoc
// Responsibility:   Reading of here-document bodies.
// Dependencies:     ast, parser
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading of here-document bodies.

use super::Parser;
use super::word::Stop;
use crate::ast::{Word, WordPart};

impl Parser {
    /// Reads the bodies of the here-documents named on the line that ended.
    ///
    /// A body ends at the line that equals the delimiter. A body whose
    /// delimiter was quoted is literal text; any other body is read like the
    /// inside of double quotes, except that a double quote is an ordinary
    /// character.
    pub(super) fn read_heredoc_bodies(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        let mut lines = std::mem::take(&mut self.pending_lines).into_iter();
        for doc in pending {
            let opened = lines.next().unwrap_or(self.line);
            let mut body = String::new();
            let mut closed = false;
            while self.peek().is_some() {
                let mut line = String::new();
                while let Some(c) = self.peek() {
                    if c == '\n' {
                        break;
                    }
                    line.push(c);
                    self.bump();
                }
                if self.peek() == Some('\n') {
                    self.bump();
                }
                let text = if doc.strip_tabs {
                    line.trim_start_matches('\t')
                } else {
                    line.as_str()
                };
                if text == doc.delimiter {
                    closed = true;
                    break;
                }
                body.push_str(text);
                body.push('\n');
            }
            if !closed && self.streaming {
                // The rest of the body may come with the next text.
                self.need_more = true;
            } else if !closed {
                let ended = if self.src.last() == Some(&'\n') {
                    self.line.saturating_sub(1).max(1)
                } else {
                    self.line
                };
                self.warnings.push(format!(
                    "line {ended}: warning: here-document at line {opened} delimited by end-of-file (wanted `{}')",
                    doc.delimiter
                ));
            }
            doc.raw.borrow_mut().clone_from(&body);
            let word = if doc.quoted {
                Word::new(vec![WordPart::SingleQuoted(body)])
            } else {
                let mut sub = self.sub(&body);
                sub.heredoc_mode = true;
                match sub.parse_parts(&Stop::End, true, false) {
                    Ok(parts) => Word::new(parts),
                    Err(_) => Word::new(vec![WordPart::SingleQuoted(body)]),
                }
            };
            *doc.body.borrow_mut() = word;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::{Command, RedirKind, WordPart};
    use crate::dialect::Dialect;
    use crate::parser::parse;

    /// Covers the case: reads quoted and unquoted bodies.
    #[test]
    fn reads_quoted_and_unquoted_bodies() {
        let program = parse("cat <<'EOF'\n$x\nEOF\ncat <<EOF\n$x\nEOF\n", Dialect::Sh).unwrap();
        assert_eq!(program.items.len(), 2);
        let body = |index: usize| match &program.items[index].and_or.first.commands[0] {
            Command::Simple(simple) => match &simple.redirects[0].kind {
                RedirKind::HereDoc(doc) => doc.body.borrow().clone(),
                other => panic!("unexpected {other:?}"),
            },
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(
            body(0).parts,
            vec![WordPart::SingleQuoted("$x\n".to_owned())]
        );
        assert!(matches!(body(1).parts[0], WordPart::Param(_)));
    }

    /// Covers the case: strips leading tabs with dash.
    #[test]
    fn strips_leading_tabs_with_dash() {
        let program = parse("cat <<-EOF\n\tone\n\tEOF\n", Dialect::Sh).unwrap();
        match &program.items[0].and_or.first.commands[0] {
            Command::Simple(simple) => match &simple.redirects[0].kind {
                RedirKind::HereDoc(doc) => {
                    assert_eq!(doc.body.borrow().static_text().as_deref(), Some("one\n"));
                    assert!(doc.strip_tabs);
                }
                other => panic!("unexpected {other:?}"),
            },
            other => panic!("unexpected {other:?}"),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
