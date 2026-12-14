// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::vars
// Responsibility:   Shell variables: scalars, indexed and associative arrays, attributes and scopes.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Shell variables: scalars, indexed and associative arrays, attributes and scopes.

use std::collections::{BTreeMap, HashMap};

/// Deepest chain of name references that is followed.
const MAX_NAMEREF_DEPTH: usize = 8;

/// The value of a variable.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    /// A string.
    Scalar(String),
    /// An indexed array; indexes may be sparse.
    Indexed(BTreeMap<i64, String>),
    /// An associative array; the pairs are kept in order of insertion and
    /// listed in the order of the hash table of bash.
    Assoc(Vec<(String, String)>),
}

/// Initial number of buckets of the hash table of an associative array in bash.
const ASSOC_BUCKETS: usize = 1024;

/// The hash function of the tables of bash: FNV-1 over the bytes taken as
/// signed characters.
fn bash_hash(key: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for byte in key.bytes() {
        hash = hash.wrapping_mul(16_777_619);
        // The byte is extended as a signed `char` is.
        hash ^= u32::from_ne_bytes(i32::from(i8::from_ne_bytes([byte])).to_ne_bytes());
    }
    hash
}

/// Returns the pairs of an associative array in the order in which bash lists
/// them: by bucket of its hash table, the newest entry of a bucket first. The
/// pairs are given in order of insertion.
pub(crate) fn assoc_in_order(pairs: &[(String, String)]) -> Vec<&(String, String)> {
    let keys: Vec<&str> = pairs.iter().map(|(key, _)| key.as_str()).collect();
    table_order(&keys, ASSOC_BUCKETS)
        .into_iter()
        .filter_map(|index| pairs.get(index))
        .collect()
}

/// Returns the indexes of `keys`, given in order of insertion, in the order in
/// which a hash table of bash with `buckets` initial buckets lists them.
pub(crate) fn table_order(keys: &[&str], buckets: usize) -> Vec<usize> {
    let mut size = buckets;
    let mut table: Vec<Vec<usize>> = vec![Vec::new(); size];
    let slot =
        |key: &str, size: usize| usize::try_from(bash_hash(key)).unwrap_or_default() & (size - 1);
    for (index, key) in keys.iter().enumerate() {
        if let Some(chain) = table.get_mut(slot(key, size)) {
            chain.insert(0, index);
        }
        // The table grows fourfold when it holds twice as many entries as buckets.
        if index + 1 >= size * 2 {
            let grown = size * 4;
            let mut next: Vec<Vec<usize>> = vec![Vec::new(); grown];
            for chain in &table {
                for &member in chain {
                    if let Some(key) = keys.get(member)
                        && let Some(target) = next.get_mut(slot(key, grown))
                    {
                        target.insert(0, member);
                    }
                }
            }
            table = next;
            size = grown;
        }
    }
    table.into_iter().flatten().collect()
}

impl Value {
    /// Returns the value that `$name` gives: the scalar, or element 0 of an array.
    pub(crate) fn scalar(&self) -> Option<&str> {
        match self {
            Self::Scalar(text) => Some(text),
            Self::Indexed(map) => map.get(&0).map(String::as_str),
            Self::Assoc(pairs) => pairs
                .iter()
                .find(|(key, _)| key == "0")
                .map(|(_, value)| value.as_str()),
        }
    }

    /// Returns every element value in order; a scalar is one element.
    pub(crate) fn values(&self) -> Vec<String> {
        match self {
            Self::Scalar(text) => vec![text.clone()],
            Self::Indexed(map) => map.values().cloned().collect(),
            Self::Assoc(pairs) => assoc_in_order(pairs)
                .into_iter()
                .map(|(_, value)| value.clone())
                .collect(),
        }
    }

    /// Returns every key: the indexes of an indexed array as text, the keys of
    /// an associative array, or `0` for a scalar.
    pub(crate) fn keys(&self) -> Vec<String> {
        match self {
            Self::Scalar(_) => vec!["0".to_owned()],
            Self::Indexed(map) => map.keys().map(i64::to_string).collect(),
            Self::Assoc(pairs) => assoc_in_order(pairs)
                .into_iter()
                .map(|(key, _)| key.clone())
                .collect(),
        }
    }

    /// Returns the number of elements.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Returns the number of the elements of the value.
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Scalar(_) => 1,
            Self::Indexed(map) => map.len(),
            Self::Assoc(pairs) => pairs.len(),
        }
    }

    /// Returns whether the value is an array.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Returns whether the value is an array.
    pub(crate) const fn is_array(&self) -> bool {
        !matches!(self, Self::Scalar(_))
    }
}

/// A variable with its attributes.
#[derive(Debug, Clone, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each field is one independent attribute of a variable"
)]
pub(crate) struct Variable {
    /// The value; `None` for a variable that is declared and not set.
    pub(crate) value: Option<Value>,
    /// `declare -x`
    pub(crate) exported: bool,
    /// `declare -r`
    pub(crate) readonly: bool,
    /// `declare -i`
    pub(crate) integer: bool,
    /// `declare -l`
    pub(crate) lower: bool,
    /// `declare -u`
    pub(crate) upper: bool,
    /// `declare -c`
    pub(crate) capitalize: bool,
    /// `declare -n`
    pub(crate) nameref: bool,
    /// `declare -t`
    pub(crate) trace: bool,
    /// An array that `declare` made without a value; bash lists it without `=()`
    /// until something is assigned.
    pub(crate) unassigned: bool,
}

impl Variable {
    /// Creates an exported or plain scalar variable.
    pub(crate) fn scalar(text: impl Into<String>, exported: bool) -> Self {
        Self {
            value: Some(Value::Scalar(text.into())),
            exported,
            ..Self::default()
        }
    }

    /// Applies the case attributes to `text`; outside a UTF-8 locale only the
    /// ASCII letters change.
    fn convert_case(&self, text: String, utf8: bool) -> String {
        let upper = |s: &str| {
            if utf8 {
                s.to_uppercase()
            } else {
                s.to_ascii_uppercase()
            }
        };
        let lower = |s: &str| {
            if utf8 {
                s.to_lowercase()
            } else {
                s.to_ascii_lowercase()
            }
        };
        if self.upper {
            upper(&text)
        } else if self.lower {
            lower(&text)
        } else if self.capitalize {
            let mut chars = text.chars();
            match chars.next() {
                Some(first) => {
                    let mut result = upper(&first.to_string());
                    result.push_str(&lower(chars.as_str()));
                    result
                }
                None => text,
            }
        } else {
            text
        }
    }
}

/// The variables of a shell: the global table and the scopes of function calls.
#[derive(Debug, Clone, Default)]
pub(crate) struct Variables {
    globals: HashMap<String, Variable>,
    scopes: Vec<HashMap<String, Variable>>,
}

impl Variables {
    /// Creates an empty table.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Adds the variables of the process environment, exported.
    pub(crate) fn import_environment(
        &mut self,
        environment: impl IntoIterator<Item = (String, String)>,
    ) {
        for (name, value) in environment {
            if is_valid_name(&name) {
                self.globals.insert(name, Variable::scalar(value, true));
            }
        }
    }

    /// Returns a copy of the variable `name` that is visible now.
    pub(crate) fn snapshot(&self, name: &str) -> Option<Variable> {
        self.find(name).cloned()
    }

    /// Puts back a variable that [`Variables::snapshot`] returned; `None` unsets it.
    pub(crate) fn restore(&mut self, name: &str, saved: Option<Variable>) {
        let in_scope = self
            .scopes
            .iter()
            .rposition(|scope| scope.contains_key(name));
        match (saved, in_scope) {
            (Some(variable), Some(index)) => {
                if let Some(scope) = self.scopes.get_mut(index) {
                    scope.insert(name.to_owned(), variable);
                }
            }
            (Some(variable), None) => {
                self.globals.insert(name.to_owned(), variable);
            }
            (None, Some(index)) => {
                if let Some(scope) = self.scopes.get_mut(index) {
                    scope.remove(name);
                }
            }
            (None, None) => {
                self.globals.remove(name);
            }
        }
    }

    /// Stores `variable` in the global table without any check.
    pub(crate) fn insert_raw(&mut self, name: &str, variable: Variable) {
        self.globals.insert(name.to_owned(), variable);
    }

    /// Starts the scope of a function call.
    pub(crate) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    /// Ends the scope of a function call and discards its variables.
    pub(crate) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    /// Returns the number of function scopes.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Returns the depth of the scopes.
    pub(crate) fn scope_depth(&self) -> usize {
        self.scopes.len()
    }

    /// Finds the variable in the innermost scope that defines it.
    fn find(&self, name: &str) -> Option<&Variable> {
        for scope in self.scopes.iter().rev() {
            if let Some(variable) = scope.get(name) {
                return Some(variable);
            }
        }
        self.globals.get(name)
    }

    /// Finds the variable for modification in the innermost scope that defines it.
    fn find_mut(&mut self, name: &str) -> Option<&mut Variable> {
        let in_scope = self
            .scopes
            .iter()
            .rposition(|scope| scope.contains_key(name));
        match in_scope {
            Some(index) => self
                .scopes
                .get_mut(index)
                .and_then(|scope| scope.get_mut(name)),
            None => self.globals.get_mut(name),
        }
    }

    /// Follows name references from `name` and returns the final name.
    pub(crate) fn resolve(&self, name: &str) -> String {
        let mut current = name.to_owned();
        for _ in 0..MAX_NAMEREF_DEPTH {
            match self.find(&current) {
                Some(variable) if variable.nameref => {
                    match variable.value.as_ref().and_then(Value::scalar) {
                        Some(target) if !target.is_empty() && target != current => {
                            current = target.to_owned();
                        }
                        _ => break,
                    }
                }
                _ => break,
            }
        }
        current
    }

    /// Returns the variable `name` after name references are followed.
    pub(crate) fn get(&self, name: &str) -> Option<&Variable> {
        let resolved = self.resolve(name);
        self.find(&resolved)
    }

    /// Returns the value of `$name`: the scalar or element 0 of an array.
    pub(crate) fn get_scalar(&self, name: &str) -> Option<String> {
        if let Some((base, subscript)) = self.element_reference(name) {
            return match self.get(&base).and_then(|variable| variable.value.as_ref()) {
                Some(Value::Assoc(_)) => self.element_by_key(&base, &subscript),
                _ => self.element_by_index(&base, subscript.trim().parse().unwrap_or(0)),
            };
        }
        self.get(name)
            .and_then(|variable| variable.value.as_ref())
            .and_then(Value::scalar)
            .map(str::to_owned)
    }

    /// Splits the target of a name reference that designates an array element
    /// (`declare -n e='arr[1]'`) into the array name and the subscript text.
    fn element_reference(&self, name: &str) -> Option<(String, String)> {
        let resolved = self.resolve(name);
        let open = resolved.find('[')?;
        let inner = resolved.strip_suffix(']')?;
        if open == 0 {
            return None;
        }
        Some((resolved[..open].to_owned(), inner[open + 1..].to_owned()))
    }

    /// Applies the case attributes (`-u`, `-l`) of the variable to `text`.
    pub(crate) fn apply_case(&self, name: &str, text: String) -> String {
        match self.get(name) {
            Some(variable) => variable.convert_case(text, self.utf8_locale()),
            None => text,
        }
    }

    /// Returns whether the locale in the variables `LC_ALL`, `LC_CTYPE` and
    /// `LANG` encodes characters in UTF-8.
    pub(crate) fn utf8_locale(&self) -> bool {
        for name in ["LC_ALL", "LC_CTYPE", "LANG"] {
            if let Some(value) = self.get_scalar(name)
                && !value.is_empty()
            {
                let upper = value.to_ascii_uppercase();
                return upper.contains("UTF-8") || upper.contains("UTF8");
            }
        }
        false
    }

    /// Returns the largest index of the indexed array `name`.
    pub(crate) fn max_index(&self, name: &str) -> Option<i64> {
        match self.get(name).and_then(|variable| variable.value.as_ref()) {
            Some(Value::Indexed(map)) => map.keys().next_back().copied(),
            Some(Value::Scalar(_)) => Some(0),
            _ => None,
        }
    }

    /// Returns element `index` of an indexed array, or the scalar for index 0.
    pub(crate) fn element_by_index(&self, name: &str, index: i64) -> Option<String> {
        match self.get(name).and_then(|variable| variable.value.as_ref()) {
            Some(Value::Indexed(map)) => map.get(&index).cloned(),
            Some(Value::Scalar(text)) if index == 0 => Some(text.clone()),
            Some(Value::Assoc(pairs)) => pairs
                .iter()
                .find(|(key, _)| *key == index.to_string())
                .map(|(_, value)| value.clone()),
            _ => None,
        }
    }

    /// Returns element `key` of an associative array.
    pub(crate) fn element_by_key(&self, name: &str, key: &str) -> Option<String> {
        match self.get(name).and_then(|variable| variable.value.as_ref()) {
            Some(Value::Assoc(pairs)) => pairs
                .iter()
                .find(|(existing, _)| existing == key)
                .map(|(_, value)| value.clone()),
            _ => None,
        }
    }

    /// Returns whether `name` is set.
    pub(crate) fn is_set(&self, name: &str) -> bool {
        self.get(name)
            .is_some_and(|variable| variable.value.is_some())
    }

    /// Returns the attributes and value of the variable, creating a global
    /// unset variable when it does not exist.
    fn entry(&mut self, name: &str) -> &mut Variable {
        let resolved = self.resolve(name);
        let scope_index = self
            .scopes
            .iter()
            .rposition(|scope| scope.contains_key(&resolved));
        if let Some(index) = scope_index
            && let Some(scope) = self.scopes.get_mut(index)
        {
            return scope.entry(resolved).or_default();
        }
        self.globals.entry(resolved).or_default()
    }

    /// Checks that the variable is writable.
    fn check_writable(&self, name: &str) -> Result<(), String> {
        if self.get(name).is_some_and(|variable| variable.readonly) {
            Err(format!("{}: readonly variable", self.resolve(name)))
        } else {
            Ok(())
        }
    }

    /// Assigns a scalar, applying the case attributes.
    ///
    /// # Errors
    ///
    /// Returns the message `NAME: readonly variable` when the variable is read-only.
    pub(crate) fn set_scalar(&mut self, name: &str, value: String) -> Result<(), String> {
        if let Some((base, subscript)) = self.element_reference(name) {
            return if matches!(
                self.get(&base).and_then(|variable| variable.value.as_ref()),
                Some(Value::Assoc(_))
            ) {
                self.set_key(&base, &subscript, value)
            } else {
                self.set_index(&base, subscript.trim().parse().unwrap_or(0), value)
            };
        }
        self.check_writable(name)?;
        let utf8 = self.utf8_locale();
        let variable = self.entry(name);
        variable.unassigned = false;
        let value = variable.convert_case(value, utf8);
        match &mut variable.value {
            Some(Value::Indexed(map)) => {
                map.insert(0, value);
            }
            Some(Value::Assoc(pairs)) => set_pair(pairs, "0", value),
            slot => *slot = Some(Value::Scalar(value)),
        }
        Ok(())
    }

    /// Appends text to a scalar (`name+=text`).
    ///
    /// # Errors
    ///
    /// Returns the message `NAME: readonly variable` when the variable is read-only.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    /// Appends the text to the scalar variable.
    pub(crate) fn append_scalar(&mut self, name: &str, text: &str) -> Result<(), String> {
        let mut current = self.get_scalar(name).unwrap_or_default();
        current.push_str(text);
        self.set_scalar(name, current)
    }

    /// Assigns element `index` of an indexed array, creating the array.
    ///
    /// # Errors
    ///
    /// Returns an error message for a read-only variable or an associative array.
    pub(crate) fn set_index(
        &mut self,
        name: &str,
        index: i64,
        value: String,
    ) -> Result<(), String> {
        self.check_writable(name)?;
        let utf8 = self.utf8_locale();
        let variable = self.entry(name);
        variable.unassigned = false;
        let value = variable.convert_case(value, utf8);
        match &mut variable.value {
            Some(Value::Indexed(map)) => {
                map.insert(index, value);
            }
            Some(Value::Scalar(old)) => {
                let mut map = BTreeMap::new();
                map.insert(0, std::mem::take(old));
                map.insert(index, value);
                variable.value = Some(Value::Indexed(map));
            }
            Some(Value::Assoc(pairs)) => set_pair(pairs, &index.to_string(), value),
            slot @ None => {
                let mut map = BTreeMap::new();
                map.insert(index, value);
                *slot = Some(Value::Indexed(map));
            }
        }
        Ok(())
    }

    /// Assigns element `key` of an associative array.
    ///
    /// # Errors
    ///
    /// Returns an error message for a read-only variable.
    pub(crate) fn set_key(&mut self, name: &str, key: &str, value: String) -> Result<(), String> {
        self.check_writable(name)?;
        let utf8 = self.utf8_locale();
        let variable = self.entry(name);
        variable.unassigned = false;
        let value = variable.convert_case(value, utf8);
        match &mut variable.value {
            Some(Value::Assoc(pairs)) => set_pair(pairs, key, value),
            slot => {
                let mut pairs = Vec::new();
                set_pair(&mut pairs, key, value);
                *slot = Some(Value::Assoc(pairs));
            }
        }
        Ok(())
    }

    /// Replaces the whole value of a variable.
    ///
    /// # Errors
    ///
    /// Returns the message `NAME: readonly variable` when the variable is read-only.
    pub(crate) fn set_value(&mut self, name: &str, value: Value) -> Result<(), String> {
        self.check_writable(name)?;
        let variable = self.entry(name);
        variable.unassigned = false;
        variable.value = Some(value);
        Ok(())
    }

    /// Returns a mutable reference to the attributes of `name`, creating the
    /// variable unset when it does not exist.
    pub(crate) fn attributes_mut(&mut self, name: &str) -> &mut Variable {
        self.entry(name)
    }

    /// Declares `name` in the innermost function scope, hiding an outer variable.
    ///
    /// Outside functions the variable is declared globally.
    pub(crate) fn declare_local(&mut self, name: &str) {
        match self.scopes.last_mut() {
            Some(scope) => {
                scope.entry(name.to_owned()).or_default();
            }
            None => {
                self.globals.entry(name.to_owned()).or_default();
            }
        }
    }

    /// Returns whether `name` is declared in the innermost function scope.
    pub(crate) fn is_local(&self, name: &str) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| scope.contains_key(name))
    }

    /// Removes a variable or one element of an array.
    ///
    /// # Errors
    ///
    /// Returns the message `NAME: cannot unset: readonly variable`.
    pub(crate) fn unset(&mut self, name: &str) -> Result<(), String> {
        let resolved = self.resolve(name);
        self.unset_exact(&resolved)
    }

    /// Removes the variable `name` itself: `unset -n` removes a name
    /// reference and not its target.
    ///
    /// # Errors
    ///
    /// Returns the message `NAME: cannot unset: readonly variable`.
    pub(crate) fn unset_exact(&mut self, resolved: &str) -> Result<(), String> {
        let resolved = resolved.to_owned();
        if self
            .find(&resolved)
            .is_some_and(|variable| variable.readonly)
        {
            return Err(format!("{resolved}: cannot unset: readonly variable"));
        }
        if let Some(scope) = self.scopes.last_mut()
            && let Some(variable) = scope.get_mut(&resolved)
        {
            // A local variable stays declared but unset, so that the global
            // value of the same name does not show through.
            *variable = Variable::default();
            return Ok(());
        }
        for scope in self.scopes.iter_mut().rev() {
            if scope.remove(&resolved).is_some() {
                return Ok(());
            }
        }
        self.globals.remove(&resolved);
        Ok(())
    }

    /// Removes element `index` of an indexed array or `key` of an associative one.
    ///
    /// # Errors
    ///
    /// Returns the message `NAME: cannot unset: readonly variable`.
    pub(crate) fn unset_element(
        &mut self,
        name: &str,
        index: Option<i64>,
        key: &str,
    ) -> Result<(), String> {
        let resolved = self.resolve(name);
        if self
            .find(&resolved)
            .is_some_and(|variable| variable.readonly)
        {
            return Err(format!("{resolved}: cannot unset: readonly variable"));
        }
        if let Some(variable) = self.find_mut(&resolved) {
            let scalar_element =
                matches!((&variable.value, index), (Some(Value::Scalar(_)), Some(0)));
            if scalar_element {
                variable.value = None;
            } else if let Some(value) = &mut variable.value {
                match (value, index) {
                    (Value::Indexed(map), Some(index)) => {
                        map.remove(&index);
                    }
                    (Value::Assoc(pairs), _) => pairs.retain(|(existing, _)| existing != key),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Returns the exported scalar variables, with function scopes applied.
    pub(crate) fn exported(&self) -> Vec<(String, String)> {
        let mut merged: HashMap<&str, &Variable> = HashMap::new();
        for (name, variable) in &self.globals {
            merged.insert(name, variable);
        }
        for scope in &self.scopes {
            for (name, variable) in scope {
                merged.insert(name, variable);
            }
        }
        let mut result: Vec<(String, String)> = merged
            .into_iter()
            .filter(|(_, variable)| variable.exported)
            .filter_map(|(name, variable)| {
                variable
                    .value
                    .as_ref()
                    .filter(|value| matches!(value, Value::Scalar(_)))
                    .and_then(Value::scalar)
                    .map(|value| (name.to_owned(), value.to_owned()))
            })
            .collect();
        result.sort();
        result
    }

    /// Returns the sorted names of all variables that are visible.
    pub(crate) fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.globals.keys().cloned().collect();
        for scope in &self.scopes {
            names.extend(scope.keys().cloned());
        }
        names.sort();
        names.dedup();
        names
    }
}

/// Sets the value of the key in the list of pairs.
fn set_pair(pairs: &mut Vec<(String, String)>, key: &str, value: String) {
    match pairs.iter_mut().find(|(existing, _)| existing == key) {
        Some(pair) => pair.1 = value,
        None => pairs.push((key.to_owned(), value)),
    }
}

/// Returns whether `name` is a valid variable name.
pub(crate) fn is_valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::{Value, Variable, Variables, is_valid_name};

    /// Covers the case: sets and reads scalars.
    #[test]
    fn sets_and_reads_scalars() {
        let mut vars = Variables::new();
        vars.set_scalar("a", "x".to_owned()).unwrap();
        assert_eq!(vars.get_scalar("a").as_deref(), Some("x"));
        assert!(vars.is_set("a"));
        assert!(!vars.is_set("b"));
    }

    /// Covers the case: readonly blocks assignment and unset.
    #[test]
    fn readonly_blocks_assignment_and_unset() {
        let mut vars = Variables::new();
        vars.set_scalar("a", "x".to_owned()).unwrap();
        vars.attributes_mut("a").readonly = true;
        assert_eq!(
            vars.set_scalar("a", "y".to_owned()).unwrap_err(),
            "a: readonly variable"
        );
        assert!(vars.unset("a").is_err());
    }

    /// Covers the case: converts scalar to indexed array.
    #[test]
    fn converts_scalar_to_indexed_array() {
        let mut vars = Variables::new();
        vars.set_scalar("a", "x".to_owned()).unwrap();
        vars.set_index("a", 2, "z".to_owned()).unwrap();
        let value = vars.get("a").and_then(|v| v.value.clone()).unwrap();
        assert_eq!(value.values(), ["x", "z"]);
        assert_eq!(value.keys(), ["0", "2"]);
    }

    /// Covers the case: scopes hide and restore variables.
    #[test]
    fn scopes_hide_and_restore_variables() {
        let mut vars = Variables::new();
        vars.set_scalar("a", "outer".to_owned()).unwrap();
        vars.push_scope();
        vars.declare_local("a");
        vars.set_scalar("a", "inner".to_owned()).unwrap();
        assert_eq!(vars.get_scalar("a").as_deref(), Some("inner"));
        vars.pop_scope();
        assert_eq!(vars.get_scalar("a").as_deref(), Some("outer"));
    }

    /// Covers the case: follows name references.
    #[test]
    fn follows_name_references() {
        let mut vars = Variables::new();
        vars.set_scalar("target", "1".to_owned()).unwrap();
        vars.set_scalar("ref", "target".to_owned()).unwrap();
        vars.attributes_mut("ref").nameref = true;
        assert_eq!(vars.get_scalar("ref").as_deref(), Some("1"));
        vars.set_scalar("ref", "2".to_owned()).unwrap();
        assert_eq!(vars.get_scalar("target").as_deref(), Some("2"));
    }

    /// Covers the case: applies case attributes.
    #[test]
    fn applies_case_attributes() {
        let mut vars = Variables::new();
        vars.attributes_mut("u").upper = true;
        vars.set_scalar("u", "abc".to_owned()).unwrap();
        assert_eq!(vars.get_scalar("u").as_deref(), Some("ABC"));
    }

    /// Covers the case: lists only exported scalars.
    #[test]
    fn lists_only_exported_scalars() {
        let mut vars = Variables::new();
        vars.import_environment([("A".to_owned(), "1".to_owned())]);
        vars.set_scalar("B", "2".to_owned()).unwrap();
        assert_eq!(vars.exported(), [("A".to_owned(), "1".to_owned())]);
        vars.attributes_mut("B").exported = true;
        assert_eq!(vars.exported().len(), 2);
    }

    /// Covers the case: associative arrays keep insertion order.
    #[test]
    fn associative_arrays_keep_insertion_order() {
        let mut vars = Variables::new();
        vars.set_key("m", "z", "1".to_owned()).unwrap();
        vars.set_key("m", "a", "2".to_owned()).unwrap();
        vars.set_key("m", "z", "3".to_owned()).unwrap();
        let value = vars.get("m").and_then(|v| v.value.clone()).unwrap();
        assert_eq!(
            value,
            Value::Assoc(vec![
                ("z".to_owned(), "3".to_owned()),
                ("a".to_owned(), "2".to_owned())
            ])
        );
    }

    /// Covers the case: validates names.
    #[test]
    fn validates_names() {
        assert!(is_valid_name("a_1"));
        assert!(!is_valid_name("1a"));
        let variable = Variable::scalar("v", true);
        assert!(variable.exported);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
