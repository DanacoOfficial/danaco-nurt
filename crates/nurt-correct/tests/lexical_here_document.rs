// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/lexical_here_document.rs
// Responsibility:   Here-documents reach the translation through the front part of correction.
// Dependencies:     lexical_support, nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! A here-document spans several lines. The front part of correction keeps
//! its body in the statement that opens it, so that `cat > FILE <<'EOF'` is
//! translated to `write` and does not reach the parser as separate lines.

mod lexical_support;

use lexical_support::{Catalog, correction, syntax};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_correct::lexical::front;
use nurt_correct::tables::load_embedded;
use nurt_syntax::print::print;

/// The canonical text of the corrected program, or the refusal.
fn corrected(text: &str) -> Result<String, Error> {
    let tables = load_embedded().expect("embedded tables");
    let catalog = Catalog::load();
    front(
        text,
        &syntax(SyntaxVariant::A),
        &correction(),
        &tables,
        &catalog,
    )
    .map(|result| {
        print(&result.document, SyntaxVariant::A)
            .trim_end()
            .to_owned()
    })
}

#[test]
fn quoted_delimiter_writes_the_body_as_it_is() {
    assert_eq!(
        corrected("cat > /srv/a.txt <<'EOF'\nhello $HOME\nbye\nEOF").unwrap(),
        "write \"/srv/a.txt\" \"hello $HOME\\nbye\\n\" mode: overwrite"
    );
}

#[test]
fn double_redirection_appends() {
    assert_eq!(
        corrected("cat >> /srv/a.txt <<\"EOF\"\nhello\nEOF\n").unwrap(),
        "write \"/srv/a.txt\" \"hello\\n\" mode: append"
    );
}

#[test]
fn unquoted_delimiter_without_expansion_and_tab_stripping() {
    assert_eq!(
        corrected("cat > /srv/a.txt <<EOF\nhello\nEOF").unwrap(),
        "write \"/srv/a.txt\" \"hello\\n\" mode: overwrite"
    );
    assert_eq!(
        corrected("cat > /srv/a.txt <<-EOF\n\thello\n\tEOF").unwrap(),
        "write \"/srv/a.txt\" \"hello\\n\" mode: overwrite"
    );
}

#[test]
fn unquoted_delimiter_with_expansion_is_refused_with_the_reason() {
    let error = corrected("cat > /srv/a.txt <<EOF\nhome=$HOME\nEOF").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
    assert!(
        error.message.contains("quote the delimiter"),
        "{}",
        error.message
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
