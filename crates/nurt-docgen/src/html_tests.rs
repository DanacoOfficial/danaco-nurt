// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-docgen/src/html_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (html_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::markdown::parse;

fn html_of(source: &str) -> Rendered {
    render(&parse(source), &|url| url.to_string())
}

#[test]
fn escapes_html_in_text_and_code() {
    let rendered = html_of("a <b> & `<c>`");
    assert_eq!(
        rendered.html,
        "<p>a &lt;b&gt; &amp; <code>&lt;c&gt;</code></p>\n"
    );
}

#[test]
fn slugifies_heading_text() {
    assert_eq!(slugify("Input and output"), "input-and-output");
    assert_eq!(slugify("`git.status` (1)"), "git-status-1");
}

#[test]
fn a_suffixed_id_never_repeats_the_id_of_another_heading() {
    let ids = |source: &str| -> Vec<String> {
        html_of(source)
            .headings
            .into_iter()
            .map(|heading| heading.id)
            .collect()
    };
    assert_eq!(
        ids("## Same\n\n## Same 2\n\n## Same\n"),
        ["same", "same-2", "same-3"]
    );
    assert_eq!(
        ids("## Same\n\n## Same\n\n## Same 2\n"),
        ["same", "same-2", "same-2-2"]
    );
}

#[test]
fn assigns_unique_heading_ids() {
    let rendered = html_of("## Same\n\n## Same\n");
    let ids: Vec<&str> = rendered.headings.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(ids, vec!["same", "same-2"]);
}

#[test]
fn renders_code_block_language_class_and_role() {
    let rendered = html_of("```nurt example\nfind \"/a\"\n```\n\n```text\nx\n```\n");
    assert_eq!(
        rendered.html,
        "<pre data-role=\"example\"><code class=\"language-nurt\">find &quot;/a&quot;</code></pre>\n<pre><code class=\"language-text\">x</code></pre>\n"
    );
}

#[test]
fn renders_table_with_header_scope() {
    let rendered = html_of("| A |\n|---|\n| x |\n");
    assert!(rendered.html.contains("<th scope=\"col\">A</th>"));
    assert!(rendered.html.contains("<td>x</td>"));
}

#[test]
fn renders_tight_list_without_paragraphs() {
    let rendered = html_of("- a\n- b\n");
    assert_eq!(rendered.html, "<ul>\n<li>a\n</li>\n<li>b\n</li>\n</ul>\n");
}

#[test]
fn renders_loose_list_with_paragraphs() {
    let rendered = html_of("- a\n\n- b\n");
    assert_eq!(
        rendered.html,
        "<ul>\n<li><p>a</p>\n</li>\n<li><p>b</p>\n</li>\n</ul>\n"
    );
}

#[test]
fn renders_hard_break_as_line_break_element() {
    let rendered = html_of("a\\\nb");
    assert_eq!(rendered.html, "<p>a<br>\nb</p>\n");
}

#[test]
fn rewrites_link_destinations() {
    let rendered = render(&parse("[a](x.md)"), &|url| url.replace(".md", ".html"));
    assert_eq!(rendered.html, "<p><a href=\"x.html\">a</a></p>\n");
}

#[test]
fn replaces_links_with_active_schemes() {
    for url in [
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        "java&#x09;script:x",
        " data:text/html;base64,AAAA",
        "vbscript:x",
    ] {
        let rendered = html_of(&format!("[a](<{url}>)"));
        assert_eq!(rendered.html, "<p><a href=\"#\">a</a></p>\n", "{url}");
    }
    let kept = html_of("[a](https://example.com/?q=1&r=2) [b](#anchor) [c](data.md)");
    assert!(
        kept.html
            .contains("href=\"https://example.com/?q=1&amp;r=2\"")
    );
    assert!(kept.html.contains("href=\"#anchor\"") && kept.html.contains("href=\"data.md\""));
}

#[test]
fn escapes_quotes_in_link_destinations() {
    let rendered = html_of("[a](<x\"onmouseover=\"y>)");
    assert_eq!(
        rendered.html,
        "<p><a href=\"x&quot;onmouseover=&quot;y\">a</a></p>\n"
    );
}

#[test]
fn slug_of_multi_byte_heading_is_deterministic() {
    assert_eq!(slugify("Za\u{17c}\u{f3}\u{142}\u{107} Nurt"), "za-nurt");
    assert_eq!(slugify("\u{17c}\u{f3}\u{142}"), "");
    let rendered = html_of("# \u{17c}\u{f3}\u{142}\n\n# \u{107}\n");
    let ids: Vec<&str> = rendered.headings.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(ids, vec!["section", "section-2"]);
}

#[test]
fn structure_check_accepts_rendered_documents() {
    let rendered = html_of("# T\n\n- a\n  - b\n\n| A |\n|---|\n| x |\n\n```text\nx\n```\n");
    assert!(check_structure(&rendered.html).is_empty());
}

#[test]
fn structure_check_reports_unbalanced_tags() {
    let problems = check_structure("<div><p>text</div>");
    assert_eq!(
        problems,
        vec!["end tag div closes p", "element div is not closed"]
    );
}

#[test]
fn structure_check_ignores_void_elements_and_comments() {
    assert!(check_structure("<!-- <b> --><p>a<br>b<hr></p>").is_empty());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
