// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::utility::secure
// Responsibility:   SecureString objects, ConvertTo-SecureString, ConvertFrom-SecureString and the execution policy cmdlets.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `SecureString` objects, `ConvertTo-SecureString`,
//! `ConvertFrom-SecureString`, `Get-ExecutionPolicy` and
//! `Set-ExecutionPolicy`.
//!
//! A `SecureString` is a custom object of the type
//! `System.Security.SecureString` with the property `Length`; its text is
//! kept in a hidden member read with [`secure_text`]. There is no DPAPI, so
//! the text of `ConvertFrom-SecureString` is not portable to Windows
//! PowerShell: it is a keyed stream cipher built on SHA-256 (the workspace
//! has no AES implementation; the digest is implemented here) with an
//! initialization vector and a check tag,
//! prefixed with `nurt-ss1|`. Without `-Key` the key is fixed, which makes
//! the text an obfuscation and not protection.

use std::sync::Arc;

use nurt_ps_runtime::{
    CmdletContext, CommandRegistry, ErrorCategory, Platform, PsMember, PsObject, RuntimeError,
    Value,
};

use crate::clixml::{base64_decode, base64_encode};
use crate::support::{Args, Flow, Run, Spec, nothing, p, sw};
use crate::utility::misc::next_u64;
use crate::values::{custom, get_member};

const MODULE_SECURITY: &str = "Microsoft.PowerShell.Security";
const HIDDEN: &str = "\u{1}Plain";
const PREFIX: &str = "nurt-ss1|";
const DEFAULT_KEY: &[u8] = b"danaco-nurt-securestring-default";

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    register_convertto_securestring(registry, platform);
    register_get_executionpolicy(registry, platform);
}

/// Performs the step of `register` that covers `ConvertTo-SecureString`.
fn register_convertto_securestring(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "ConvertTo-SecureString",
        MODULE_SECURITY,
        "Converts plain text or encrypted strings to secure strings.",
    )
    .params(vec![
        p("String", "string")
            .position(0)
            .mandatory()
            .from_pipeline(),
        p("SecureKey", "object").position(1),
        sw("AsPlainText"),
        sw("Force"),
        p("Key", "byte[]"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), to_secure_step, nothing)
    });

    Spec::new(
        "ConvertFrom-SecureString",
        MODULE_SECURITY,
        "Converts a secure string to an encrypted standard string.",
    )
    .params(vec![
        p("SecureString", "object")
            .position(0)
            .mandatory()
            .from_pipeline(),
        p("SecureKey", "object").position(1),
        p("Key", "byte[]"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), from_secure_step, nothing)
    });
}

/// Performs the step of `register` that covers `Get-ExecutionPolicy`.
fn register_get_executionpolicy(registry: &mut CommandRegistry, platform: Platform) {
    Spec::new(
        "Get-ExecutionPolicy",
        MODULE_SECURITY,
        "Gets the execution policies for the current session.",
    )
    .params(vec![p("Scope", "string").position(0), sw("List")])
    .add(registry, platform, || {
        Flow::boxed((), get_policy_step, nothing)
    });

    Spec::new(
        "Set-ExecutionPolicy",
        MODULE_SECURITY,
        "Sets the PowerShell execution policies for Windows computers.",
    )
    .should_process(nurt_ps_runtime::cmdlet::ConfirmImpact::Medium)
    .params(vec![
        p("ExecutionPolicy", "string").position(0).mandatory(),
        p("Scope", "string").position(1),
        sw("Force"),
    ])
    .add(registry, platform, || {
        Flow::boxed((), set_policy_step, nothing)
    });
}

/// A `SecureString` holding `text`.
#[must_use]
pub fn secure_string(text: &str) -> Value {
    let object = PsObject::custom();
    object.insert_type_name("System.Security.SecureString");
    object.set_member(PsMember::NoteProperty {
        name: "Length".to_owned(),
        value: Value::Int32(num_traits::AsPrimitive::<i32>::as_(text.chars().count())),
    });
    object.set_member(PsMember::NoteProperty {
        name: HIDDEN.to_owned(),
        value: Value::from(text),
    });
    Value::Object(Arc::new(object))
}

/// The text of a `SecureString` made by [`secure_string`].
#[must_use]
pub fn secure_text(value: &Value) -> Option<String> {
    match value {
        Value::Object(object) => match object.member(HIDDEN) {
            Some(PsMember::NoteProperty {
                value: Value::String(text),
                ..
            }) => Some(text.to_string()),
            _ => None,
        },
        _ => None,
    }
}

/// Returns the bytes of the key value.
fn key_bytes(value: Option<Value>) -> Result<Vec<u8>, RuntimeError> {
    let Some(value) = value else {
        return Ok(DEFAULT_KEY.to_vec());
    };
    let mut bytes = Vec::new();
    for item in crate::values::items_of(&value) {
        match crate::values::num_i64(&item) {
            Some(number) if (0..=255).contains(&number) => {
                bytes.push(num_traits::AsPrimitive::<u8>::as_(number))
            }
            _ => {
                return Err(RuntimeError::argument(
                    "Cannot convert the key to bytes: every element must be a number from 0 to 255.",
                )
                .with_id("ConvertToSecureStringKeyInvalid"));
            }
        }
    }
    if !matches!(bytes.len(), 16 | 24 | 32) {
        return Err(RuntimeError::new(
            "System.Security.Cryptography.CryptographicException",
            "Key not valid for use in specified state.",
        )
        .with_id("ImportSecureString_InvalidArgument_CryptographicError")
        .with_category(ErrorCategory::InvalidArgument));
    }
    Ok(bytes)
}

const ROUND_CONSTANTS: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 of `data`.
pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = data.to_vec();
    let bit_length = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());
    for chunk in message.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (slot, bytes) in w.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *slot = u32::from_be_bytes(*bytes);
        }
        for index in 16..64 {
            let word = |back: usize| w.get(index - back).copied().unwrap_or_default();
            let s0 = word(15).rotate_right(7) ^ word(15).rotate_right(18) ^ (word(15) >> 3);
            let s1 = word(2).rotate_right(17) ^ word(2).rotate_right(19) ^ (word(2) >> 10);
            let next = word(16)
                .wrapping_add(s0)
                .wrapping_add(word(7))
                .wrapping_add(s1);
            if let Some(slot) = w.get_mut(index) {
                *slot = next;
            }
        }
        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        let mut f = state[5];
        let mut g = state[6];
        let mut h = state[7];
        for (constant, word) in ROUND_CONSTANTS.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(choice)
                .wrapping_add(*constant)
                .wrapping_add(*word);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }
    let mut digest = [0u8; 32];
    for (bytes, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(state.iter()) {
        *bytes = word.to_be_bytes();
    }
    digest
}

/// Returns the key stream of the requested length.
fn keystream(key: &[u8], iv: &[u8], length: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(length + 32);
    let mut counter: u64 = 0;
    while out.len() < length {
        let mut block = Vec::new();
        block.extend_from_slice(key);
        block.extend_from_slice(iv);
        block.extend_from_slice(&counter.to_le_bytes());
        out.extend_from_slice(&sha256(&block));
        counter += 1;
    }
    out.truncate(length);
    out
}

fn tag_of(key: &[u8], text: &[u8]) -> [u8; 8] {
    let mut block = b"tag".to_vec();
    block.extend_from_slice(key);
    block.extend_from_slice(text);
    let digest = sha256(&block);
    digest.first_chunk::<8>().copied().unwrap_or_default()
}

/// Initialization vector of one sealed text: 16 bytes of the random source of
/// the operating system. The shared generator of the cmdlets, which
/// `Get-Random -SetSeed` makes repeatable, is used only when the system source
/// fails.
fn random_iv() -> [u8; 16] {
    let half = || {
        getrandom::u64()
            .unwrap_or_else(|_| next_u64())
            .to_le_bytes()
    };
    let (first, second) = (half(), half());
    let mut iv = [0u8; 16];
    for (slot, byte) in iv.iter_mut().zip(first.iter().chain(second.iter())) {
        *slot = *byte;
    }
    iv
}

/// Encrypts text with the given key bytes.
pub(crate) fn seal(text: &str, key: &[u8]) -> String {
    let iv = random_iv();
    let plain = text.as_bytes();
    let stream = keystream(key, &iv, plain.len());
    let mut payload = Vec::with_capacity(24 + plain.len());
    payload.extend_from_slice(&iv);
    payload.extend_from_slice(&tag_of(key, plain));
    for (byte, mask) in plain.iter().zip(stream.iter()) {
        payload.push(byte ^ mask);
    }
    format!("{PREFIX}{}", base64_encode(&payload))
}

/// Decrypts the output of [`seal`].
pub(crate) fn open(sealed: &str, key: &[u8]) -> Result<String, RuntimeError> {
    let invalid = || {
        RuntimeError::new(
            "System.Security.Cryptography.CryptographicException",
            "Key not valid for use in specified state.",
        )
        .with_id("ImportSecureString_InvalidArgument_CryptographicError")
        .with_category(ErrorCategory::InvalidArgument)
    };
    let body = sealed.trim().strip_prefix(PREFIX).ok_or_else(invalid)?;
    let payload = base64_decode(body).ok_or_else(invalid)?;
    if payload.len() < 24 {
        return Err(invalid());
    }
    let (iv, rest) = payload.split_at(16);
    let (tag, cipher) = rest.split_at(8);
    let stream = keystream(key, iv, cipher.len());
    let plain: Vec<u8> = cipher
        .iter()
        .zip(stream.iter())
        .map(|(c, m)| c ^ m)
        .collect();
    if tag_of(key, &plain) != tag {
        return Err(invalid());
    }
    String::from_utf8(plain).map_err(|_| invalid())
}

/// Implements the ConvertTo-SecureString cmdlet.
fn to_secure_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let Some(text) = args.text(cx, "String") else {
        return Ok(());
    };
    if args.flag("AsPlainText") {
        return cx.write_object(secure_string(&text));
    }
    let key = if args.has("SecureKey") {
        let secret = args
            .value("SecureKey")
            .and_then(|v| secure_text(&v))
            .unwrap_or_default();
        secret.into_bytes()
    } else {
        key_bytes(args.value("Key"))?
    };
    let plain = open(&text, &key)?;
    cx.write_object(secure_string(&plain))
}

/// Implements the ConvertFrom-SecureString cmdlet.
fn from_secure_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let Some(value) = args.value("SecureString") else {
        return Ok(());
    };
    let Some(text) = secure_text(&value) else {
        return Err(RuntimeError::argument(
            "Cannot bind parameter 'SecureString'. The value is not a SecureString.",
        )
        .with_id("ParameterBindingArgumentTransformationError"));
    };
    let key = if args.has("SecureKey") {
        args.value("SecureKey")
            .and_then(|v| secure_text(&v))
            .unwrap_or_default()
            .into_bytes()
    } else {
        key_bytes(args.value("Key"))?
    };
    cx.write_object(Value::from(seal(&text, &key)))
}

/// Implements the Get-ExecutionPolicy cmdlet.
fn get_policy_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    if args.flag("List") {
        for scope in [
            "MachinePolicy",
            "UserPolicy",
            "Process",
            "CurrentUser",
            "LocalMachine",
        ] {
            let policy = if scope == "LocalMachine" {
                "Bypass"
            } else {
                "Undefined"
            };
            cx.write_object(custom(vec![
                ("Scope", Value::from(scope)),
                ("ExecutionPolicy", Value::from(policy)),
            ]))?;
        }
        return Ok(());
    }
    cx.write_object(Value::from("Bypass"))
}

/// Implements the Set-ExecutionPolicy cmdlet.
fn set_policy_step(_state: &mut (), cx: &mut dyn CmdletContext, args: &Args) -> Run {
    let policy = args.text(cx, "ExecutionPolicy").unwrap_or_default();
    let known = [
        "Restricted",
        "AllSigned",
        "RemoteSigned",
        "Unrestricted",
        "Bypass",
        "Undefined",
        "Default",
    ];
    if !known.iter().any(|name| name.eq_ignore_ascii_case(&policy)) {
        return Err(crate::support::bad_value("ExecutionPolicy", &policy));
    }
    if cx.should_process("PowerShell execution policy", "Set-ExecutionPolicy")? {
        cx.write_verbose(&format!(
            "The execution policy {policy} is accepted; Danaco Nurt runs every script (policy Bypass)."
        ));
    }
    Ok(())
}

/// The user name and password of a `PSCredential`-like object.
///
/// # Errors
///
/// The error of reading a member.
pub(crate) fn credential_parts(
    cx: &mut dyn CmdletContext,
    credential: &Value,
) -> Result<Option<(String, String)>, RuntimeError> {
    let user = get_member(cx, credential, "UserName")?;
    let password = get_member(cx, credential, "Password")?;
    match (user, password) {
        (Some(user), Some(password)) => {
            let secret = secure_text(&password).unwrap_or_else(|| cx.to_text(&password));
            Ok(Some((cx.to_text(&user), secret)))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::{open, seal, secure_string, secure_text, sha256};

    /// Returns the hexadecimal form of the bytes.
    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Covers the case: sha256 of known inputs.
    #[test]
    fn sha256_of_known_inputs() {
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    /// Covers the case: sealed text opens with the same key only.
    #[test]
    fn sealed_text_opens_with_the_same_key_only() {
        let key = b"0123456789abcdef";
        let sealed = seal("p\u{141}ain", key);
        assert!(sealed.starts_with("nurt-ss1|"));
        assert_eq!(open(&sealed, key).ok().as_deref(), Some("p\u{141}ain"));
        assert!(open(&sealed, b"fedcba9876543210").is_err());
    }

    /// Covers the case: secure string keeps its text hidden from properties.
    #[test]
    fn secure_string_keeps_its_text_hidden_from_properties() {
        let secret = secure_string("abc");
        assert_eq!(secure_text(&secret).as_deref(), Some("abc"));
        assert_eq!(secure_text(&nurt_ps_runtime::Value::from("abc")), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
