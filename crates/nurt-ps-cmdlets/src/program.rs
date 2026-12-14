// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::program
// Responsibility:   Builder of programs of the Nurt command language.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Builder of programs of the Nurt command language.
//!
//! A program is the text of one command with positional arguments, named
//! arguments (`name: value`) and stages joined by `|>`. Texts are written
//! as string literals with [`nurt_ps_runtime::gateway::nurt_string`].

use nurt_ps_runtime::gateway::nurt_string;

/// A command of the Nurt language under construction.
#[derive(Clone, Debug)]
pub(crate) struct Prog {
    text: String,
}

impl Prog {
    /// A command `name` without arguments.
    pub(crate) fn new(name: &str) -> Prog {
        Prog {
            text: name.to_owned(),
        }
    }

    /// A positional text argument.
    pub(crate) fn arg(mut self, value: &str) -> Prog {
        self.text.push(' ');
        self.text.push_str(&nurt_string(value));
        self
    }

    /// A positional argument written as it is (a number, a list).
    pub(crate) fn raw(mut self, value: &str) -> Prog {
        self.text.push(' ');
        self.text.push_str(value);
        self
    }

    /// A positional list of texts: `["a", "b"]`.
    pub(crate) fn args(mut self, values: &[String]) -> Prog {
        self.text.push(' ');
        self.text.push_str(&list_text(values));
        self
    }

    /// A named text argument.
    pub(crate) fn opt(mut self, name: &str, value: &str) -> Prog {
        self.text.push(' ');
        self.text.push_str(name);
        self.text.push_str(": ");
        self.text.push_str(&nurt_string(value));
        self
    }

    /// A named argument written as it is.
    pub(crate) fn opt_raw(mut self, name: &str, value: &str) -> Prog {
        self.text.push(' ');
        self.text.push_str(name);
        self.text.push_str(": ");
        self.text.push_str(value);
        self
    }

    /// A named boolean argument.
    pub(crate) fn opt_bool(self, name: &str, value: bool) -> Prog {
        self.opt_raw(name, if value { "true" } else { "false" })
    }

    /// A named integer argument.
    pub(crate) fn opt_int(self, name: &str, value: i64) -> Prog {
        self.opt_raw(name, &value.to_string())
    }

    /// A named list-of-texts argument.
    pub(crate) fn opt_list(self, name: &str, values: &[String]) -> Prog {
        let list = list_text(values);
        self.opt_raw(name, &list)
    }

    /// A named map-of-texts argument: `{"key": "value"}`.
    pub(crate) fn opt_map(self, name: &str, entries: &[(String, String)]) -> Prog {
        let mut map = String::from("{");
        for (index, (key, value)) in entries.iter().enumerate() {
            if index > 0 {
                map.push_str(", ");
            }
            map.push_str(&nurt_string(key));
            map.push_str(": ");
            map.push_str(&nurt_string(value));
        }
        map.push('}');
        self.opt_raw(name, &map)
    }

    /// Appends a stage: `|> stage`.
    pub(crate) fn pipe(mut self, stage: Prog) -> Prog {
        self.text.push_str(" |> ");
        self.text.push_str(&stage.text);
        self
    }

    /// The program text.
    pub(crate) fn text(&self) -> String {
        self.text.clone()
    }
}

/// `["a", "b"]` as the language writes a list of texts.
pub(crate) fn list_text(values: &[String]) -> String {
    let mut list = String::from("[");
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            list.push_str(", ");
        }
        list.push_str(&nurt_string(value));
    }
    list.push(']');
    list
}

/// A duration in the notation of the language: whole milliseconds as
/// `1500ms`, whole seconds as `2s`.
pub(crate) fn duration_text(milliseconds: i64) -> String {
    if milliseconds % 1000 == 0 {
        format!("{}s", milliseconds / 1000)
    } else {
        format!("{milliseconds}ms")
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
