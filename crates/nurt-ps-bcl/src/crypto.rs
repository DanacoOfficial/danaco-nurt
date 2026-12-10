// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::crypto
// Responsibility:   System.Security.Cryptography: hashes, HMAC, random numbers, AES, PBKDF2, certificates.
// Dependencies:     nurt-ps-runtime, aes, md-5, sha1, sha2, x509-parser
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `System.Security.Cryptography`.
//!
//! Hash functions come from the RustCrypto crates. HMAC and PBKDF2 are built
//! on them in this file, so the key handling matches RFC 2104 for every hash.
//! The block cipher is the `aes` crate; the modes (ECB, CBC, GCM) and the
//! padding schemes are implemented here on single-block operations. Only
//! 12-byte GCM nonces are accepted, the size every .NET caller uses.
//!
//! Certificates are parsed, never validated: no chain building, no
//! revocation, no private keys (a PKCS#12 file is reported as unsupported).

use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use aes::{Aes128, Aes192, Aes256};
use md5::Md5;
use nurt_ps_runtime::context::CallContext;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::types::MemberInfo;
use nurt_ps_runtime::value::{DateTimeKind, PsArray, PsDateTime, Value, arg};
use parking_lot::Mutex;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

use crate::base::{BclObject, BclType, MemberResult, Module, ValueResult, defs, make, state_of};
use crate::datefmt::utc_to_local;
use crate::enums::{CIPHER_MODE, PADDING_MODE};
use crate::io::StreamData;
use crate::util::{
    arg_null, arg_range, byte_array, enum_arg, enum_value, hex_lower, no_ctor, not_supported,
    plain_i128, random_fill, text_arg, to_bytes, to_i32, to_usize,
};

const BLOCK: usize = 16;
const CRYPTO_NS: &str = "System.Security.Cryptography";

/// A `System.Security.Cryptography.CryptographicException`.
pub(crate) fn crypto_error(message: &str) -> RuntimeError {
    RuntimeError::new(format!("{CRYPTO_NS}.CryptographicException"), message)
}

/// The hash functions of the emulated types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HashKind {
    /// MD5.
    Md5,
    /// SHA-1.
    Sha1,
    /// SHA-256.
    Sha256,
    /// SHA-384.
    Sha384,
    /// SHA-512.
    Sha512,
}

fn bytes_of<T: AsRef<[u8]>>(output: T) -> Vec<u8> {
    output.as_ref().to_vec()
}

impl HashKind {
    /// The kind named like a .NET hash algorithm name (`SHA256`, `SHA-256`).
    pub(crate) fn from_name(name: &str) -> Option<HashKind> {
        let folded: String = name
            .to_ascii_lowercase()
            .chars()
            .filter(|c| *c != '-' && *c != '_')
            .collect();
        match folded.as_str() {
            "md5" => Some(HashKind::Md5),
            "sha1" | "sha" => Some(HashKind::Sha1),
            "sha256" => Some(HashKind::Sha256),
            "sha384" => Some(HashKind::Sha384),
            "sha512" => Some(HashKind::Sha512),
            _ => None,
        }
    }

    /// The `HashAlgorithmName` text.
    pub(crate) fn name(self) -> &'static str {
        match self {
            HashKind::Md5 => "MD5",
            HashKind::Sha1 => "SHA1",
            HashKind::Sha256 => "SHA256",
            HashKind::Sha384 => "SHA384",
            HashKind::Sha512 => "SHA512",
        }
    }

    /// The full name of the concrete .NET type.
    pub(crate) fn type_name(self) -> &'static str {
        match self {
            HashKind::Md5 => "System.Security.Cryptography.MD5",
            HashKind::Sha1 => "System.Security.Cryptography.SHA1",
            HashKind::Sha256 => "System.Security.Cryptography.SHA256",
            HashKind::Sha384 => "System.Security.Cryptography.SHA384",
            HashKind::Sha512 => "System.Security.Cryptography.SHA512",
        }
    }

    /// Size of the digest in bits.
    pub(crate) fn bits(self) -> i32 {
        match self {
            HashKind::Md5 => 128,
            HashKind::Sha1 => 160,
            HashKind::Sha256 => 256,
            HashKind::Sha384 => 384,
            HashKind::Sha512 => 512,
        }
    }

    /// Returns the block size of the hash algorithm in bytes.
    fn block_size(self) -> usize {
        match self {
            HashKind::Md5 | HashKind::Sha1 | HashKind::Sha256 => 64,
            HashKind::Sha384 | HashKind::Sha512 => 128,
        }
    }

    /// The digest of `data`.
    pub(crate) fn digest(self, data: &[u8]) -> Vec<u8> {
        match self {
            HashKind::Md5 => bytes_of(Md5::digest(data)),
            HashKind::Sha1 => bytes_of(Sha1::digest(data)),
            HashKind::Sha256 => bytes_of(Sha256::digest(data)),
            HashKind::Sha384 => bytes_of(Sha384::digest(data)),
            HashKind::Sha512 => bytes_of(Sha512::digest(data)),
        }
    }
}

/// HMAC of RFC 2104.
pub(crate) fn hmac(kind: HashKind, key: &[u8], data: &[u8]) -> Vec<u8> {
    let block = kind.block_size();
    let mut padded = if key.len() > block {
        kind.digest(key)
    } else {
        key.to_vec()
    };
    padded.resize(block, 0);
    let mut inner: Vec<u8> = padded.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(data);
    let inner_digest = kind.digest(&inner);
    let mut outer: Vec<u8> = padded.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&inner_digest);
    kind.digest(&outer)
}

/// PBKDF2 of RFC 8018 with HMAC as the pseudorandom function.
pub(crate) fn pbkdf2(
    kind: HashKind,
    password: &[u8],
    salt: &[u8],
    iterations: u32,
    length: usize,
) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(length);
    let mut index: u32 = 1;
    while out.len() < length {
        let mut seed = salt.to_vec();
        seed.extend_from_slice(&index.to_be_bytes());
        let mut round = hmac(kind, password, &seed);
        let mut total = round.clone();
        for _ in 1..iterations {
            round = hmac(kind, password, &round);
            for (acc, byte) in total.iter_mut().zip(&round) {
                *acc ^= byte;
            }
        }
        out.extend_from_slice(&total);
        index = index.wrapping_add(1);
    }
    out.truncate(length);
    out
}

/// The bytes of a `byte[]` argument or the rest of a stream.
fn input_bytes(cx: &mut dyn CallContext, value: &Value) -> Result<Vec<u8>, RuntimeError> {
    if let Some(stream) = state_of::<StreamData>(value) {
        let mut inner = stream.0.lock();
        let start = inner.pos.min(inner.bytes.len());
        let rest = inner.bytes.get(start..).unwrap_or_default().to_vec();
        inner.pos = inner.bytes.len();
        return Ok(rest);
    }
    to_bytes(cx, value)
}

/// The bytes of `(buffer)` or `(buffer, offset, count)` arguments.
fn input_range(cx: &mut dyn CallContext, args: &[Value]) -> Result<Vec<u8>, RuntimeError> {
    if args.len() == 3 {
        let data = to_bytes(cx, &arg(args, 0))?;
        let offset = to_usize(cx, &arg(args, 1), "offset")?;
        let count = to_usize(cx, &arg(args, 2), "count")?;
        match offset.checked_add(count).filter(|e| *e <= data.len()) {
            Some(end) => Ok(data.get(offset..end).unwrap_or_default().to_vec()),
            None => Err(arg_range("count")),
        }
    } else {
        input_bytes(cx, &arg(args, 0))
    }
}

/// Fills the array with the bytes.
fn fill_array(array: &PsArray, bytes: &[u8]) {
    let mut items = array.items.write();
    for (slot, byte) in items.iter_mut().zip(bytes) {
        *slot = Value::Byte(*byte);
    }
}

/// Returns the given number of random bytes.
fn random_bytes(count: usize) -> Vec<u8> {
    let mut buffer = vec![0u8; count];
    random_fill(&mut buffer);
    buffer
}

/// Returns a random number below the bound.
fn random_below(bound: u32) -> u32 {
    if bound <= 1 {
        return 0;
    }
    let limit = u32::MAX - (u32::MAX % bound);
    loop {
        let mut raw = [0u8; 4];
        random_fill(&mut raw);
        let candidate = u32::from_le_bytes(raw);
        if candidate < limit {
            return candidate % bound;
        }
    }
}

/// Compares the two byte slices in constant time.
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

// ---------------------------------------------------------------------------
// Hash algorithms
// ---------------------------------------------------------------------------

/// State of a hash algorithm object.
pub(crate) struct HashData {
    kind: HashKind,
    last: Mutex<Option<Vec<u8>>>,
}

/// Builds the hash object of the type and the algorithm.
fn hash_object(type_name: &str, kind: HashKind) -> ValueResult {
    make(
        type_name,
        HashData {
            kind,
            last: Mutex::new(None),
        },
    )
}

/// Builds the hash object for the algorithm named in the arguments.
fn hash_factory(args: &[Value], cx: &mut dyn CallContext) -> MemberResult {
    match args {
        [] => Ok(Some(hash_object(
            HashKind::Sha1.type_name(),
            HashKind::Sha1,
        )?)),
        [name] => {
            let wanted = text_arg(cx, name);
            match HashKind::from_name(&wanted) {
                Some(kind) => Ok(Some(hash_object(kind.type_name(), kind)?)),
                None => Ok(Some(Value::Null)),
            }
        }
        _ => Ok(None),
    }
}

/// `System.Security.Cryptography.HashAlgorithm`: the factory method only.
pub(crate) struct HashBaseModule;

impl Module for HashBaseModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if name == "create" {
            return hash_factory(args, cx);
        }
        Ok(None)
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[(
                "Create",
                "System.Security.Cryptography.HashAlgorithm Create(string hashName)",
            )],
            true,
        )
    }
}

/// `MD5`, `SHA1`, `SHA256`, `SHA384`, `SHA512`.
pub(crate) struct HashModule(pub(crate) HashKind);

impl Module for HashModule {
    /// Constructs the hash algorithm object of the type.
    fn construct(&self, ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        if args.is_empty() {
            hash_object(&ty.name, self.0)
        } else {
            Err(no_ctor(&ty.name))
        }
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        match (name, args.len()) {
            ("create", 0) => Ok(Some(hash_object(&ty.name, self.0)?)),
            ("create", 1) => hash_factory(args, cx),
            ("hashdata", 1) => {
                let data = input_bytes(cx, &arg(args, 0))?;
                Ok(Some(byte_array(cx, &self.0.digest(&data))))
            }
            _ => Ok(None),
        }
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(state) = obj.data::<HashData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("computehash", 1 | 3) => {
                let data = input_range(cx, args)?;
                let digest = state.kind.digest(&data);
                *state.last.lock() = Some(digest.clone());
                Ok(Some(byte_array(cx, &digest)))
            }
            ("initialize" | "clear", 0) => {
                *state.last.lock() = None;
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(state) = obj.data::<HashData>() else {
            return Ok(None);
        };
        Ok(match name {
            "hash" => Some(match state.last.lock().clone() {
                Some(bytes) => byte_array(cx, &bytes),
                None => Value::Null,
            }),
            "hashsize" => Some(Value::Int32(state.kind.bits())),
            "inputblocksize" | "outputblocksize" => Some(Value::Int32(1)),
            "canreusetransform" | "cantransformmultipleblocks" => Some(Value::Bool(true)),
            _ => None,
        })
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Create",
                    "System.Security.Cryptography.HashAlgorithm Create()",
                ),
                ("HashData", "byte[] HashData(byte[] source)"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("ComputeHash", "byte[] ComputeHash(byte[] buffer)"),
                ("Clear", "void Clear()"),
                ("Dispose", "void Dispose()"),
                ("Initialize", "void Initialize()"),
                ("Hash", "byte[] Hash {get;}"),
                ("HashSize", "int HashSize {get;}"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// HMAC
// ---------------------------------------------------------------------------

struct HmacData {
    kind: HashKind,
    key: Mutex<Vec<u8>>,
    last: Mutex<Option<Vec<u8>>>,
}

/// `HMACMD5`, `HMACSHA1`, `HMACSHA256`, `HMACSHA384`, `HMACSHA512`.
pub(crate) struct HmacModule(pub(crate) HashKind);

impl Module for HmacModule {
    /// Constructs the keyed hash object from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let key = match args {
            [] => random_bytes(self.0.block_size()),
            [one] => {
                if one.is_null() {
                    return Err(arg_null("key"));
                }
                to_bytes(cx, one)?
            }
            _ => return Err(no_ctor(&ty.name)),
        };
        make(
            &ty.name,
            HmacData {
                kind: self.0,
                key: Mutex::new(key),
                last: Mutex::new(None),
            },
        )
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if name == "hashdata" && args.len() == 2 {
            let key = to_bytes(cx, &arg(args, 0))?;
            let data = input_bytes(cx, &arg(args, 1))?;
            return Ok(Some(byte_array(cx, &hmac(self.0, &key, &data))));
        }
        Ok(None)
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(state) = obj.data::<HmacData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("computehash", 1 | 3) => {
                let data = input_range(cx, args)?;
                let key = state.key.lock().clone();
                let mac = hmac(state.kind, &key, &data);
                *state.last.lock() = Some(mac.clone());
                Ok(Some(byte_array(cx, &mac)))
            }
            ("initialize" | "clear", 0) => {
                *state.last.lock() = None;
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(state) = obj.data::<HmacData>() else {
            return Ok(None);
        };
        Ok(match name {
            "key" => {
                let key = state.key.lock().clone();
                Some(byte_array(cx, &key))
            }
            "hash" => Some(match state.last.lock().clone() {
                Some(bytes) => byte_array(cx, &bytes),
                None => Value::Null,
            }),
            "hashsize" => Some(Value::Int32(state.kind.bits())),
            "hashname" => Some(Value::string(state.kind.name())),
            _ => None,
        })
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(state) = obj.data::<HmacData>() else {
            return Ok(false);
        };
        if name == "key" {
            *state.key.lock() = to_bytes(cx, &value)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[("HashData", "byte[] HashData(byte[] key, byte[] source)")],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("ComputeHash", "byte[] ComputeHash(byte[] buffer)"),
                ("Clear", "void Clear()"),
                ("Dispose", "void Dispose()"),
                ("Initialize", "void Initialize()"),
                ("Hash", "byte[] Hash {get;}"),
                ("HashSize", "int HashSize {get;}"),
                ("HashName", "string HashName {get;}"),
                ("Key", "byte[] Key {get;set;}"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// HashAlgorithmName
// ---------------------------------------------------------------------------

struct HashName(String);

/// Builds the hash algorithm name value.
fn hash_name_value(name: &str) -> ValueResult {
    make(
        &format!("{CRYPTO_NS}.HashAlgorithmName"),
        HashName(name.to_owned()),
    )
}

/// The hash function an argument names: a `HashAlgorithmName` or its text.
fn hash_kind_arg(cx: &mut dyn CallContext, value: &Value) -> Result<HashKind, RuntimeError> {
    let text = match state_of::<HashName>(value) {
        Some(name) => name.0.clone(),
        None => text_arg(cx, value),
    };
    HashKind::from_name(&text)
        .ok_or_else(|| crypto_error(&format!("'{text}' is not a known hash algorithm.")))
}

/// `System.Security.Cryptography.HashAlgorithmName`.
pub(crate) struct HashNameModule;

impl Module for HashNameModule {
    /// Constructs the hash algorithm name from the arguments.
    fn construct(&self, _ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        match args {
            [one] => hash_name_value(&text_arg(cx, one)),
            _ => Err(no_ctor("System.Security.Cryptography.HashAlgorithmName")),
        }
    }

    /// Returns the value of the static member with the name.
    fn static_get(&self, _ty: &BclType, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        match HashKind::from_name(name) {
            Some(kind) => Ok(Some(hash_name_value(kind.name())?)),
            None => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        match (name, obj.data::<HashName>()) {
            ("name", Some(state)) => Ok(Some(Value::string(state.0.as_str()))),
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<HashName>()
            .map(|state| state.0.clone())
            .unwrap_or_default()
    }

    /// Returns whether the object equals the other value.
    fn obj_equals(&self, obj: &BclObject, other: &Value, _cx: &mut dyn CallContext) -> bool {
        match (obj.data::<HashName>(), state_of::<HashName>(other)) {
            (Some(left), Some(right)) => left.0 == right.0,
            _ => false,
        }
    }

    /// Returns the key under which the object is hashed.
    fn obj_hash_key(&self, obj: &BclObject) -> Option<String> {
        obj.data::<HashName>().map(|state| state.0.clone())
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "MD5",
                    "System.Security.Cryptography.HashAlgorithmName MD5 {get;}",
                ),
                (
                    "SHA1",
                    "System.Security.Cryptography.HashAlgorithmName SHA1 {get;}",
                ),
                (
                    "SHA256",
                    "System.Security.Cryptography.HashAlgorithmName SHA256 {get;}",
                ),
                (
                    "SHA384",
                    "System.Security.Cryptography.HashAlgorithmName SHA384 {get;}",
                ),
                (
                    "SHA512",
                    "System.Security.Cryptography.HashAlgorithmName SHA512 {get;}",
                ),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(&[("Name", "string Name {get;}")], false)
    }
}

// ---------------------------------------------------------------------------
// RandomNumberGenerator
// ---------------------------------------------------------------------------

/// Calls the method of the random number generator with the name.
fn random_call(name: &str, args: &[Value], cx: &mut dyn CallContext) -> MemberResult {
    match (name, args.len()) {
        ("fill" | "getbytes", 1) => match &arg(args, 0) {
            Value::Array(array) => {
                fill_array(array, &random_bytes(array.len()));
                Ok(Some(Value::AutomationNull))
            }
            Value::Null | Value::AutomationNull => Err(arg_null("data")),
            other => {
                let count = to_usize(cx, other, "count")?;
                Ok(Some(byte_array(cx, &random_bytes(count))))
            }
        },
        ("getnonzerobytes", 1) => match &arg(args, 0) {
            Value::Array(array) => {
                let mut bytes = random_bytes(array.len());
                for byte in &mut bytes {
                    while *byte == 0 {
                        *byte = random_bytes(1).first().copied().unwrap_or(0);
                    }
                }
                fill_array(array, &bytes);
                Ok(Some(Value::AutomationNull))
            }
            _ => Err(arg_null("data")),
        },
        ("getint32", 1) => {
            let max = to_i32(cx, &arg(args, 0))?;
            if max <= 0 {
                return Err(arg_range("toExclusive"));
            }
            Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                random_below(num_traits::AsPrimitive::<u32>::as_(max)),
            ))))
        }
        ("getint32", 2) => {
            let (min, max) = (to_i32(cx, &arg(args, 0))?, to_i32(cx, &arg(args, 1))?);
            if min >= max {
                return Err(arg_range("toExclusive"));
            }
            let span = num_traits::AsPrimitive::<u64>::as_(i64::from(max) - i64::from(min));
            let offset = if span > u64::from(u32::MAX) {
                0
            } else {
                u64::from(random_below(num_traits::AsPrimitive::<u32>::as_(span)))
            };
            Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                i64::from(min) + num_traits::AsPrimitive::<i64>::as_(offset),
            ))))
        }
        _ => Ok(None),
    }
}

/// `System.Security.Cryptography.RandomNumberGenerator`.
pub(crate) struct RandomModule;

impl Module for RandomModule {
    /// Calls the static method with the name.
    fn static_call(
        &self,
        ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if name == "create" && args.len() <= 1 {
            return Ok(Some(make(&ty.name, ())?));
        }
        random_call(name, args, cx)
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        _obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        random_call(name, args, cx)
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Create",
                    "System.Security.Cryptography.RandomNumberGenerator Create()",
                ),
                ("Fill", "void Fill(byte[] data)"),
                ("GetBytes", "byte[] GetBytes(int count)"),
                ("GetInt32", "int GetInt32(int toExclusive)"),
            ],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("GetBytes", "void GetBytes(byte[] data)"),
                ("GetNonZeroBytes", "void GetNonZeroBytes(byte[] data)"),
                ("Dispose", "void Dispose()"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// Rfc2898DeriveBytes
// ---------------------------------------------------------------------------

struct DeriveData {
    password: Vec<u8>,
    salt: Vec<u8>,
    iterations: u32,
    kind: HashKind,
    consumed: Mutex<usize>,
}

/// Returns the bytes of the password value.
fn password_bytes(cx: &mut dyn CallContext, value: &Value) -> Result<Vec<u8>, RuntimeError> {
    match value {
        Value::String(text) => Ok(text.as_bytes().to_vec()),
        Value::Null | Value::AutomationNull => Err(arg_null("password")),
        other => to_bytes(cx, other),
    }
}

/// Returns the iteration count from the value.
fn iteration_count(cx: &mut dyn CallContext, value: &Value) -> Result<u32, RuntimeError> {
    let count = to_i32(cx, value)?;
    u32::try_from(count)
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| arg_range("iterations"))
}

/// `System.Security.Cryptography.Rfc2898DeriveBytes`.
pub(crate) struct DeriveModule;

impl Module for DeriveModule {
    /// Constructs the key derivation object from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        if args.len() < 2 || args.len() > 4 {
            return Err(no_ctor(&ty.name));
        }
        let password = password_bytes(cx, &arg(args, 0))?;
        let size_form = plain_i128(&arg(args, 1)).is_some();
        let salt = if size_form {
            let size = to_usize(cx, &arg(args, 1), "saltSize")?;
            if size < 8 {
                return Err(arg_range("saltSize"));
            }
            random_bytes(size)
        } else {
            to_bytes(cx, &arg(args, 1))?
        };
        let iterations = match args.get(2) {
            Some(value) => iteration_count(cx, value)?,
            None if size_form => 1000,
            None => return Err(no_ctor(&ty.name)),
        };
        let kind = match args.get(3) {
            Some(value) => hash_kind_arg(cx, value)?,
            None => HashKind::Sha1,
        };
        make(
            &ty.name,
            DeriveData {
                password,
                salt,
                iterations,
                kind,
                consumed: Mutex::new(0),
            },
        )
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        _ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if name == "pbkdf2" && args.len() == 5 {
            let password = password_bytes(cx, &arg(args, 0))?;
            let salt = to_bytes(cx, &arg(args, 1))?;
            let iterations = iteration_count(cx, &arg(args, 2))?;
            let kind = hash_kind_arg(cx, &arg(args, 3))?;
            let length = to_usize(cx, &arg(args, 4), "outputLength")?;
            let derived = pbkdf2(kind, &password, &salt, iterations, length);
            return Ok(Some(byte_array(cx, &derived)));
        }
        Ok(None)
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(state) = obj.data::<DeriveData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("getbytes", 1) => {
                let count = to_usize(cx, &arg(args, 0), "cb")?;
                if count == 0 {
                    return Err(arg_range("cb"));
                }
                let slice = {
                    let mut consumed = state.consumed.lock();
                    let all = pbkdf2(
                        state.kind,
                        &state.password,
                        &state.salt,
                        state.iterations,
                        *consumed + count,
                    );
                    let slice = all.get(*consumed..).unwrap_or_default().to_vec();
                    *consumed += count;
                    slice
                };
                Ok(Some(byte_array(cx, &slice)))
            }
            ("reset", 0) => {
                *state.consumed.lock() = 0;
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(state) = obj.data::<DeriveData>() else {
            return Ok(None);
        };
        Ok(match name {
            "iterationcount" => Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                state.iterations,
            ))),
            "salt" => Some(byte_array(cx, &state.salt)),
            "hashalgorithm" => Some(hash_name_value(state.kind.name())?),
            _ => None,
        })
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[(
                "Pbkdf2",
                "byte[] Pbkdf2(byte[] password, byte[] salt, int iterations, System.Security.Cryptography.HashAlgorithmName hashAlgorithm, int outputLength)",
            )],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("GetBytes", "byte[] GetBytes(int cb)"),
                ("Reset", "void Reset()"),
                ("Dispose", "void Dispose()"),
                ("IterationCount", "int IterationCount {get;}"),
                ("Salt", "byte[] Salt {get;}"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// AES
// ---------------------------------------------------------------------------

enum AesKey {
    Bits128(Aes128),
    Bits192(Aes192),
    Bits256(Aes256),
}

/// Converts the bytes into a cipher block.
fn to_block(source: &[u8; BLOCK]) -> aes::Block {
    let mut block = aes::Block::default();
    AsMut::<[u8]>::as_mut(&mut block).copy_from_slice(source);
    block
}

/// Copies the cipher block into the bytes.
fn from_block(block: &aes::Block, target: &mut [u8; BLOCK]) {
    target.copy_from_slice(AsRef::<[u8]>::as_ref(block));
}

impl AesKey {
    /// Creates the AES key from the bytes.
    fn new(key: &[u8]) -> Result<AesKey, RuntimeError> {
        let invalid = || crypto_error("Specified key is not a valid size for this algorithm.");
        match key.len() {
            16 => Aes128::new_from_slice(key)
                .map(AesKey::Bits128)
                .map_err(|_| invalid()),
            24 => Aes192::new_from_slice(key)
                .map(AesKey::Bits192)
                .map_err(|_| invalid()),
            32 => Aes256::new_from_slice(key)
                .map(AesKey::Bits256)
                .map_err(|_| invalid()),
            _ => Err(invalid()),
        }
    }

    /// Encrypts the block in place.
    fn encrypt(&self, data: &mut [u8; BLOCK]) {
        let mut block = to_block(data);
        match self {
            AesKey::Bits128(cipher) => cipher.encrypt_block(&mut block),
            AesKey::Bits192(cipher) => cipher.encrypt_block(&mut block),
            AesKey::Bits256(cipher) => cipher.encrypt_block(&mut block),
        }
        from_block(&block, data);
    }

    /// Decrypts the block in place.
    fn decrypt(&self, data: &mut [u8; BLOCK]) {
        let mut block = to_block(data);
        match self {
            AesKey::Bits128(cipher) => cipher.decrypt_block(&mut block),
            AesKey::Bits192(cipher) => cipher.decrypt_block(&mut block),
            AesKey::Bits256(cipher) => cipher.decrypt_block(&mut block),
        }
        from_block(&block, data);
    }
}

const MODE_CBC: i128 = 1;
const MODE_ECB: i128 = 2;
const PAD_NONE: i128 = 1;
const PAD_PKCS7: i128 = 2;
const PAD_ZEROS: i128 = 3;
const PAD_ANSIX923: i128 = 4;
const PAD_ISO10126: i128 = 5;

/// Appends the padding of the given kind to the data.
fn apply_padding(data: &mut Vec<u8>, padding: i128) -> Result<(), RuntimeError> {
    let remainder = data.len() % BLOCK;
    match padding {
        PAD_NONE => {
            if remainder == 0 {
                Ok(())
            } else {
                Err(crypto_error("Length of the data to encrypt is invalid."))
            }
        }
        PAD_ZEROS => {
            if remainder != 0 {
                data.resize(data.len() + BLOCK - remainder, 0);
            }
            Ok(())
        }
        PAD_PKCS7 | PAD_ANSIX923 | PAD_ISO10126 => {
            let pad = BLOCK - remainder;
            let marker = num_traits::AsPrimitive::<u8>::as_(pad);
            match padding {
                PAD_PKCS7 => data.extend(std::iter::repeat_n(marker, pad)),
                PAD_ANSIX923 => {
                    data.extend(std::iter::repeat_n(0u8, pad - 1));
                    data.push(marker);
                }
                _ => {
                    data.extend(random_bytes(pad - 1));
                    data.push(marker);
                }
            }
            Ok(())
        }
        _ => Err(not_supported("The padding mode is not supported.")),
    }
}

/// Removes the padding of the given kind from the data.
fn strip_padding(data: &mut Vec<u8>, padding: i128) -> Result<(), RuntimeError> {
    if !matches!(padding, PAD_PKCS7 | PAD_ANSIX923 | PAD_ISO10126) {
        return Ok(());
    }
    let invalid = || crypto_error("Padding is invalid and cannot be removed.");
    let Some(&marker) = data.last() else {
        return Ok(());
    };
    let pad = usize::from(marker);
    if pad == 0 || pad > BLOCK || pad > data.len() {
        return Err(invalid());
    }
    let tail = data.get(data.len() - pad..).unwrap_or_default();
    let valid = match padding {
        PAD_PKCS7 => tail.iter().all(|b| *b == marker),
        PAD_ANSIX923 => tail
            .get(..pad - 1)
            .unwrap_or_default()
            .iter()
            .all(|b| *b == 0),
        _ => true,
    };
    if !valid {
        return Err(invalid());
    }
    data.truncate(data.len() - pad);
    Ok(())
}

struct TransformState {
    chain: [u8; BLOCK],
    pending: Vec<u8>,
}

/// State of an `ICryptoTransform` made by `Aes`.
pub(crate) struct TransformData {
    cipher: AesKey,
    encrypt: bool,
    mode: i128,
    padding: i128,
    iv: [u8; BLOCK],
    state: Mutex<TransformState>,
}

impl TransformData {
    /// Creates the transform state for the cipher, the direction, the mode, the padding and the initialization vector.
    fn new(cipher: AesKey, encrypt: bool, mode: i128, padding: i128, iv: [u8; BLOCK]) -> Self {
        TransformData {
            cipher,
            encrypt,
            mode,
            padding,
            iv,
            state: Mutex::new(TransformState {
                chain: iv,
                pending: Vec::new(),
            }),
        }
    }

    /// Returns whether the transform holds back the last block.
    fn holds_last_block(&self) -> bool {
        !self.encrypt && matches!(self.padding, PAD_PKCS7 | PAD_ANSIX923 | PAD_ISO10126)
    }

    /// Processes the complete blocks of the pending data and keeps the given number of bytes back.
    fn run_blocks(&self, state: &mut TransformState, keep: usize) -> Vec<u8> {
        let mut out = Vec::new();
        while state.pending.len() >= BLOCK && state.pending.len() > keep {
            let Some(head) = state.pending.first_chunk::<BLOCK>() else {
                break;
            };
            let mut block = *head;
            state.pending.drain(..BLOCK);
            if self.encrypt {
                if self.mode == MODE_CBC {
                    for (byte, chain) in block.iter_mut().zip(&state.chain) {
                        *byte ^= chain;
                    }
                }
                self.cipher.encrypt(&mut block);
                if self.mode == MODE_CBC {
                    state.chain = block;
                }
            } else {
                let cipher_block = block;
                self.cipher.decrypt(&mut block);
                if self.mode == MODE_CBC {
                    for (byte, chain) in block.iter_mut().zip(&state.chain) {
                        *byte ^= chain;
                    }
                    state.chain = cipher_block;
                }
            }
            out.extend_from_slice(&block);
        }
        out
    }

    /// Processes the data and returns the available output.
    fn update(&self, data: &[u8]) -> Vec<u8> {
        let mut state = self.state.lock();
        state.pending.extend_from_slice(data);
        let keep = if self.holds_last_block() { BLOCK } else { 0 };
        self.run_blocks(&mut state, keep)
    }

    /// Processes the final data and returns the remaining output.
    fn finish(&self, data: &[u8]) -> Result<Vec<u8>, RuntimeError> {
        let mut state = self.state.lock();
        state.pending.extend_from_slice(data);
        let result = if self.encrypt {
            let mut rest = std::mem::take(&mut state.pending);
            apply_padding(&mut rest, self.padding).map(|()| {
                state.pending = rest;
                self.run_blocks(&mut state, 0)
            })
        } else if !state.pending.len().is_multiple_of(BLOCK) {
            Err(crypto_error("Length of the data to decrypt is invalid."))
        } else {
            let mut out = self.run_blocks(&mut state, 0);
            strip_padding(&mut out, self.padding).map(|()| out)
        };
        state.chain = self.iv;
        state.pending.clear();
        result
    }
}

struct AesState {
    key: Option<Vec<u8>>,
    iv: Option<Vec<u8>>,
    key_bits: i32,
    mode: i128,
    padding: i128,
}

impl AesState {
    /// Returns the key bytes, generating a random key when none is set.
    fn key_bytes(&mut self) -> Vec<u8> {
        let bits = self.key_bits;
        self.key
            .get_or_insert_with(|| random_bytes(num_traits::AsPrimitive::<usize>::as_(bits / 8)))
            .clone()
    }

    /// Returns the initialization vector, generating a random one when none is set.
    fn iv_bytes(&mut self) -> Vec<u8> {
        self.iv.get_or_insert_with(|| random_bytes(BLOCK)).clone()
    }
}

struct AesData(Mutex<AesState>);

fn iv_array(bytes: &[u8]) -> Result<[u8; BLOCK], RuntimeError> {
    <[u8; BLOCK]>::try_from(bytes).map_err(|_| {
        crypto_error(
            "Specified initialization vector (IV) does not match the block size for this algorithm.",
        )
    })
}

/// Returns the padding argument at the index.
fn padding_arg(args: &[Value], index: usize) -> Result<i128, RuntimeError> {
    match args.get(index) {
        Some(value) => enum_arg(value, PADDING_MODE).ok_or_else(|| arg_range("paddingMode")),
        None => Ok(PAD_PKCS7),
    }
}

/// Checks that the cipher mode is supported.
fn check_mode(mode: i128) -> Result<(), RuntimeError> {
    if mode == MODE_CBC || mode == MODE_ECB {
        Ok(())
    } else {
        Err(not_supported(
            "The specified cipher mode is not valid for this algorithm.",
        ))
    }
}

/// Builds the transform for the key, the vector, the mode and the padding.
fn make_transform(
    key: &[u8],
    iv: Option<[u8; BLOCK]>,
    mode: i128,
    padding: i128,
    encrypt: bool,
) -> ValueResult {
    check_mode(mode)?;
    let cipher = AesKey::new(key)?;
    make(
        &format!("{CRYPTO_NS}.CryptoTransform"),
        TransformData::new(cipher, encrypt, mode, padding, iv.unwrap_or([0u8; BLOCK])),
    )
}

/// Transforms the whole data in one call.
fn one_shot(
    cx: &mut dyn CallContext,
    key: &[u8],
    iv: Option<[u8; BLOCK]>,
    mode: i128,
    padding: i128,
    encrypt: bool,
    data: &[u8],
) -> ValueResult {
    check_mode(mode)?;
    let cipher = AesKey::new(key)?;
    let transform = TransformData::new(cipher, encrypt, mode, padding, iv.unwrap_or([0u8; BLOCK]));
    let out = transform.finish(data)?;
    Ok(byte_array(cx, &out))
}

/// `System.Security.Cryptography.Aes`.
pub(crate) struct AesModule;

impl Module for AesModule {
    /// Constructs the AES object of the type.
    fn construct(&self, ty: &BclType, args: &[Value], _cx: &mut dyn CallContext) -> ValueResult {
        if !args.is_empty() {
            return Err(no_ctor(&ty.name));
        }
        make(
            &ty.name,
            AesData(Mutex::new(AesState {
                key: None,
                iv: None,
                key_bits: 256,
                mode: MODE_CBC,
                padding: PAD_PKCS7,
            })),
        )
    }

    /// Calls the static method with the name.
    fn static_call(
        &self,
        ty: &BclType,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        if name == "create" && args.len() <= 1 {
            return Ok(Some(self.construct(ty, &[], cx)?));
        }
        Ok(None)
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(state) = obj.data::<AesData>() else {
            return Ok(None);
        };
        let mut guard = state.0.lock();
        Ok(match name {
            "key" => {
                let key = guard.key_bytes();
                Some(byte_array(cx, &key))
            }
            "iv" => {
                let iv = guard.iv_bytes();
                Some(byte_array(cx, &iv))
            }
            "keysize" => Some(Value::Int32(guard.key_bits)),
            "blocksize" | "feedbacksize" => Some(Value::Int32(128)),
            "mode" => Some(enum_value(&format!("{CRYPTO_NS}.CipherMode"), guard.mode)),
            "padding" => Some(enum_value(
                &format!("{CRYPTO_NS}.PaddingMode"),
                guard.padding,
            )),
            _ => None,
        })
    }

    /// Sets the property with the name to the value.
    fn obj_set(
        &self,
        obj: &BclObject,
        name: &str,
        value: Value,
        cx: &mut dyn CallContext,
    ) -> Result<bool, RuntimeError> {
        let Some(state) = obj.data::<AesData>() else {
            return Ok(false);
        };
        let mut guard = state.0.lock();
        match name {
            "key" => {
                let key = to_bytes(cx, &value)?;
                if !matches!(key.len(), 16 | 24 | 32) {
                    return Err(crypto_error(
                        "Specified key is not a valid size for this algorithm.",
                    ));
                }
                guard.key_bits = num_traits::AsPrimitive::<i32>::as_(key.len() * 8);
                guard.key = Some(key);
            }
            "iv" => {
                let iv = to_bytes(cx, &value)?;
                iv_array(&iv)?;
                guard.iv = Some(iv);
            }
            "keysize" => {
                let bits = to_i32(cx, &value)?;
                if !matches!(bits, 128 | 192 | 256) {
                    return Err(crypto_error(
                        "Specified key is not a valid size for this algorithm.",
                    ));
                }
                guard.key_bits = bits;
                guard.key = None;
            }
            "mode" => {
                guard.mode = enum_arg(&value, CIPHER_MODE).ok_or_else(|| arg_range("value"))?;
            }
            "padding" => {
                guard.padding = enum_arg(&value, PADDING_MODE).ok_or_else(|| arg_range("value"))?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(state) = obj.data::<AesData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("generatekey", 0) => {
                let mut guard = state.0.lock();
                let bits = guard.key_bits;
                guard.key = Some(random_bytes(num_traits::AsPrimitive::<usize>::as_(
                    bits / 8,
                )));
                Ok(Some(Value::AutomationNull))
            }
            ("generateiv", 0) => {
                state.0.lock().iv = Some(random_bytes(BLOCK));
                Ok(Some(Value::AutomationNull))
            }
            ("createencryptor" | "createdecryptor", 0 | 2) => {
                let encrypt = name == "createencryptor";
                let (key, iv, mode, padding) = if args.len() == 2 {
                    let (mode, padding) = {
                        let guard = state.0.lock();
                        (guard.mode, guard.padding)
                    };
                    let iv = if arg(args, 1).is_null() {
                        None
                    } else {
                        Some(iv_array(&to_bytes(cx, &arg(args, 1))?)?)
                    };
                    (to_bytes(cx, &arg(args, 0))?, iv, mode, padding)
                } else {
                    let mut guard = state.0.lock();
                    let key = guard.key_bytes();
                    let iv = iv_array(&guard.iv_bytes())?;
                    (key, Some(iv), guard.mode, guard.padding)
                };
                Ok(Some(make_transform(&key, iv, mode, padding, encrypt)?))
            }
            ("encryptcbc" | "decryptcbc", 2 | 3) => {
                let data = to_bytes(cx, &arg(args, 0))?;
                let iv = iv_array(&to_bytes(cx, &arg(args, 1))?)?;
                let padding = padding_arg(args, 2)?;
                let key = state.0.lock().key_bytes();
                Ok(Some(one_shot(
                    cx,
                    &key,
                    Some(iv),
                    MODE_CBC,
                    padding,
                    name == "encryptcbc",
                    &data,
                )?))
            }
            ("encryptecb" | "decryptecb", 1 | 2) => {
                let data = to_bytes(cx, &arg(args, 0))?;
                let padding = padding_arg(args, 1)?;
                let key = state.0.lock().key_bytes();
                Ok(Some(one_shot(
                    cx,
                    &key,
                    None,
                    MODE_ECB,
                    padding,
                    name == "encryptecb",
                    &data,
                )?))
            }
            ("clear", 0) => {
                let mut guard = state.0.lock();
                guard.key = None;
                guard.iv = None;
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the static members.
    fn static_members(&self) -> Vec<MemberInfo> {
        defs(
            &[("Create", "System.Security.Cryptography.Aes Create()")],
            true,
        )
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "CreateEncryptor",
                    "System.Security.Cryptography.ICryptoTransform CreateEncryptor()",
                ),
                (
                    "CreateDecryptor",
                    "System.Security.Cryptography.ICryptoTransform CreateDecryptor()",
                ),
                (
                    "EncryptCbc",
                    "byte[] EncryptCbc(byte[] plaintext, byte[] iv)",
                ),
                (
                    "DecryptCbc",
                    "byte[] DecryptCbc(byte[] ciphertext, byte[] iv)",
                ),
                (
                    "EncryptEcb",
                    "byte[] EncryptEcb(byte[] plaintext, System.Security.Cryptography.PaddingMode paddingMode)",
                ),
                (
                    "DecryptEcb",
                    "byte[] DecryptEcb(byte[] ciphertext, System.Security.Cryptography.PaddingMode paddingMode)",
                ),
                ("GenerateKey", "void GenerateKey()"),
                ("GenerateIV", "void GenerateIV()"),
                ("Clear", "void Clear()"),
                ("Dispose", "void Dispose()"),
                ("Key", "byte[] Key {get;set;}"),
                ("IV", "byte[] IV {get;set;}"),
                ("KeySize", "int KeySize {get;set;}"),
                ("BlockSize", "int BlockSize {get;}"),
                (
                    "Mode",
                    "System.Security.Cryptography.CipherMode Mode {get;set;}",
                ),
                (
                    "Padding",
                    "System.Security.Cryptography.PaddingMode Padding {get;set;}",
                ),
            ],
            false,
        )
    }
}

/// The transform returned by `Aes.CreateEncryptor` and `CreateDecryptor`.
pub(crate) struct TransformModule;

impl Module for TransformModule {
    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(state) = obj.data::<TransformData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("transformfinalblock", 3) => {
                let data = input_range(cx, args)?;
                let out = state.finish(&data)?;
                Ok(Some(byte_array(cx, &out)))
            }
            ("transformblock", 5) => {
                let data = input_range(cx, args.get(..3).unwrap_or_default())?;
                let out = state.update(&data);
                let output = arg(args, 3);
                let Value::Array(target) = &output else {
                    return Err(arg_null("outputBuffer"));
                };
                let offset = to_usize(cx, &arg(args, 4), "outputOffset")?;
                let mut items = target.items.write();
                if offset + out.len() > items.len() {
                    return Err(arg_range("outputOffset"));
                }
                for (slot, byte) in items
                    .get_mut(offset..)
                    .unwrap_or_default()
                    .iter_mut()
                    .zip(&out)
                {
                    *slot = Value::Byte(*byte);
                }
                Ok(Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(
                    out.len(),
                ))))
            }
            _ => Ok(None),
        }
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, _obj: &BclObject, name: &str, _cx: &mut dyn CallContext) -> MemberResult {
        Ok(match name {
            "inputblocksize" | "outputblocksize" => {
                Some(Value::Int32(num_traits::AsPrimitive::<i32>::as_(BLOCK)))
            }
            "canreusetransform" | "cantransformmultipleblocks" => Some(Value::Bool(true)),
            _ => None,
        })
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "TransformBlock",
                    "int TransformBlock(byte[] inputBuffer, int inputOffset, int inputCount, byte[] outputBuffer, int outputOffset)",
                ),
                (
                    "TransformFinalBlock",
                    "byte[] TransformFinalBlock(byte[] inputBuffer, int inputOffset, int inputCount)",
                ),
                ("Dispose", "void Dispose()"),
                ("InputBlockSize", "int InputBlockSize {get;}"),
                ("OutputBlockSize", "int OutputBlockSize {get;}"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// AES-GCM
// ---------------------------------------------------------------------------

/// Multiplication in GF(2^128) of NIST SP 800-38D, with masks instead of
/// branches so that the time does not depend on the key-derived operand.
fn gf_multiply(x: u128, y: u128) -> u128 {
    const REDUCTION: u128 = 0xe1u128 << 120;
    let mut product: u128 = 0;
    let mut shifted = y;
    for bit in 0..128 {
        let take = 0u128.wrapping_sub((x >> (127 - bit)) & 1);
        product ^= shifted & take;
        let carry = 0u128.wrapping_sub(shifted & 1);
        shifted = (shifted >> 1) ^ (REDUCTION & carry);
    }
    product
}

/// Computes the GHASH of the additional data and the ciphertext.
fn ghash(h: u128, aad: &[u8], ciphertext: &[u8]) -> u128 {
    let mut state: u128 = 0;
    for part in [aad, ciphertext] {
        for chunk in part.chunks(BLOCK) {
            let mut block = [0u8; BLOCK];
            for (slot, byte) in block.iter_mut().zip(chunk) {
                *slot = *byte;
            }
            state = gf_multiply(state ^ u128::from_be_bytes(block), h);
        }
    }
    let lengths = ((aad.len() as u128 * 8) << 64) | (ciphertext.len() as u128 * 8);
    gf_multiply(state ^ lengths, h)
}

fn counter_block(nonce: &[u8; 12], counter: u32) -> [u8; BLOCK] {
    let mut block = [0u8; BLOCK];
    for (slot, byte) in block
        .iter_mut()
        .zip(nonce.iter().chain(&counter.to_be_bytes()))
    {
        *slot = *byte;
    }
    block
}

/// Returns the counter-mode key stream applied to the data.
fn gcm_stream(cipher: &AesKey, nonce: &[u8; 12], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut counter: u32 = 2;
    for chunk in data.chunks(BLOCK) {
        let mut keystream = counter_block(nonce, counter);
        cipher.encrypt(&mut keystream);
        out.extend(chunk.iter().zip(&keystream).map(|(d, k)| d ^ k));
        counter = counter.wrapping_add(1);
    }
    out
}

fn gcm_tag(cipher: &AesKey, nonce: &[u8; 12], aad: &[u8], ciphertext: &[u8]) -> [u8; BLOCK] {
    let mut zero = [0u8; BLOCK];
    cipher.encrypt(&mut zero);
    let h = u128::from_be_bytes(zero);
    let mut mask = counter_block(nonce, 1);
    cipher.encrypt(&mut mask);
    (ghash(h, aad, ciphertext) ^ u128::from_be_bytes(mask)).to_be_bytes()
}

struct GcmData {
    cipher: AesKey,
    tag_len: usize,
}

fn nonce_arg(cx: &mut dyn CallContext, value: &Value) -> Result<[u8; 12], RuntimeError> {
    let bytes = to_bytes(cx, value)?;
    <[u8; 12]>::try_from(bytes.as_slice()).map_err(|_| {
        RuntimeError::new(
            "System.ArgumentException",
            "The specified nonce is not a valid size for this algorithm. (Parameter 'nonce')",
        )
    })
}

/// Returns the array held by the value for the parameter.
fn array_of<'a>(value: &'a Value, param: &str) -> Result<&'a PsArray, RuntimeError> {
    match value {
        Value::Array(array) => Ok(array),
        _ => Err(arg_null(param)),
    }
}

/// Returns the bytes of the optional value, or no bytes.
fn optional_bytes(
    cx: &mut dyn CallContext,
    value: Option<&Value>,
) -> Result<Vec<u8>, RuntimeError> {
    match value {
        Some(found) if !found.is_null() => to_bytes(cx, found),
        _ => Ok(Vec::new()),
    }
}

/// Builds the error that reports that the buffer sizes do not match.
fn buffer_mismatch() -> RuntimeError {
    RuntimeError::new(
        "System.ArgumentException",
        "The specified buffer lengths do not match the message and tag sizes.",
    )
}

/// `System.Security.Cryptography.AesGcm`.
pub(crate) struct GcmModule;

impl Module for GcmModule {
    /// Constructs the authenticated cipher object from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        if args.is_empty() || args.len() > 2 {
            return Err(no_ctor(&ty.name));
        }
        let key = to_bytes(cx, &arg(args, 0))?;
        let tag_len = match args.get(1) {
            Some(value) => to_usize(cx, value, "tagSizeInBytes")?,
            None => 16,
        };
        if !(12..=16).contains(&tag_len) {
            return Err(arg_range("tagSizeInBytes"));
        }
        make(
            &ty.name,
            GcmData {
                cipher: AesKey::new(&key)?,
                tag_len,
            },
        )
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(state) = obj.data::<GcmData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("encrypt", 4 | 5) => {
                let nonce = nonce_arg(cx, &arg(args, 0))?;
                let plaintext = to_bytes(cx, &arg(args, 1))?;
                let (ciphertext_arg, tag_arg) = (arg(args, 2), arg(args, 3));
                let ciphertext_out = array_of(&ciphertext_arg, "ciphertext")?;
                let tag_out = array_of(&tag_arg, "tag")?;
                let aad = optional_bytes(cx, args.get(4))?;
                if ciphertext_out.len() != plaintext.len() || tag_out.len() != state.tag_len {
                    return Err(buffer_mismatch());
                }
                let ciphertext = gcm_stream(&state.cipher, &nonce, &plaintext);
                let tag = gcm_tag(&state.cipher, &nonce, &aad, &ciphertext);
                fill_array(ciphertext_out, &ciphertext);
                fill_array(tag_out, tag.get(..state.tag_len).unwrap_or_default());
                Ok(Some(Value::AutomationNull))
            }
            ("decrypt", 4 | 5) => {
                let nonce = nonce_arg(cx, &arg(args, 0))?;
                let ciphertext = to_bytes(cx, &arg(args, 1))?;
                let tag = to_bytes(cx, &arg(args, 2))?;
                let plaintext_arg = arg(args, 3);
                let plaintext_out = array_of(&plaintext_arg, "plaintext")?;
                let aad = optional_bytes(cx, args.get(4))?;
                if plaintext_out.len() != ciphertext.len() || tag.len() != state.tag_len {
                    return Err(buffer_mismatch());
                }
                let expected = gcm_tag(&state.cipher, &nonce, &aad, &ciphertext);
                if !constant_time_eq(expected.get(..state.tag_len).unwrap_or_default(), &tag) {
                    return Err(crypto_error(
                        "The computed authentication tag did not match the input authentication tag.",
                    ));
                }
                fill_array(
                    plaintext_out,
                    &gcm_stream(&state.cipher, &nonce, &ciphertext),
                );
                Ok(Some(Value::AutomationNull))
            }
            _ => Ok(None),
        }
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                (
                    "Encrypt",
                    "void Encrypt(byte[] nonce, byte[] plaintext, byte[] ciphertext, byte[] tag, byte[] associatedData)",
                ),
                (
                    "Decrypt",
                    "void Decrypt(byte[] nonce, byte[] ciphertext, byte[] tag, byte[] plaintext, byte[] associatedData)",
                ),
                ("Dispose", "void Dispose()"),
            ],
            false,
        )
    }
}

// ---------------------------------------------------------------------------
// X509Certificate2
// ---------------------------------------------------------------------------

struct CertData {
    subject: String,
    issuer: String,
    serial: String,
    version: i32,
    not_before: i64,
    not_after: i64,
    der: Vec<u8>,
}

/// Converts the rendered distinguished name into its text form.
fn name_text(rendered: &str) -> String {
    let mut parts: Vec<&str> = rendered.split(", ").collect();
    parts.reverse();
    parts.join(", ")
}

/// Parses the certificate from the bytes.
fn parse_certificate(bytes: &[u8]) -> Result<CertData, RuntimeError> {
    let invalid = || {
        crypto_error(
            "Cannot find the requested object. The certificate could not be read as DER or PEM.",
        )
    };
    let der: Vec<u8> = if bytes.starts_with(b"-----BEGIN") {
        match x509_parser::pem::parse_x509_pem(bytes) {
            Ok((_, pem)) => pem.contents,
            Err(_) => return Err(invalid()),
        }
    } else {
        bytes.to_vec()
    };
    let (_, cert) = x509_parser::parse_x509_certificate(&der).map_err(|_| invalid())?;
    Ok(CertData {
        subject: name_text(&cert.subject().to_string()),
        issuer: name_text(&cert.issuer().to_string()),
        serial: cert.raw_serial_as_string().replace(':', "").to_uppercase(),
        version: num_traits::AsPrimitive::<i32>::as_(cert.version().0) + 1,
        not_before: cert.validity().not_before.timestamp(),
        not_after: cert.validity().not_after.timestamp(),
        der: der.clone(),
    })
}

/// Converts the Unix time into a local time value.
fn local_time(unix_seconds: i64) -> Value {
    let utc = PsDateTime::from_unix(unix_seconds, 0);
    Value::DateTime(PsDateTime::new(
        utc_to_local(utc.ticks),
        DateTimeKind::Local,
    ))
}

/// Whether DER bytes start like a PKCS#12 container: a sequence whose first
/// element is the integer 3, the PFX version.
fn looks_like_pkcs12(bytes: &[u8]) -> bool {
    let header_len = match bytes.get(1) {
        Some(len) if *len & 0x80 != 0 => 2 + usize::from(*len & 0x7f),
        _ => 2,
    };
    bytes.get(header_len..header_len + 3) == Some(&[0x02, 0x01, 0x03][..])
}

/// Returns the thumbprint of the certificate.
fn thumbprint(der: &[u8]) -> String {
    hex_lower(&HashKind::Sha1.digest(der)).to_uppercase()
}

/// `System.Security.Cryptography.X509Certificates.X509Certificate2`.
pub(crate) struct CertificateModule;

impl Module for CertificateModule {
    /// Constructs the certificate object from the arguments.
    fn construct(&self, ty: &BclType, args: &[Value], cx: &mut dyn CallContext) -> ValueResult {
        let source = match args.first() {
            Some(Value::String(path)) => {
                let resolved = crate::util::fs_path(cx, path);
                crate::files::read_file_bytes(&resolved)?
            }
            Some(other) => to_bytes(cx, other)?,
            None => return Err(no_ctor(&ty.name)),
        };
        if source.first() == Some(&0x30) && looks_like_pkcs12(&source) {
            return Err(not_supported(
                "PKCS#12 containers with private keys are not supported; use a DER or PEM certificate.",
            ));
        }
        make(&ty.name, parse_certificate(&source)?)
    }

    /// Returns the value of the property with the name.
    fn obj_get(&self, obj: &BclObject, name: &str, cx: &mut dyn CallContext) -> MemberResult {
        let Some(state) = obj.data::<CertData>() else {
            return Ok(None);
        };
        Ok(match name {
            "subject" => Some(Value::string(state.subject.as_str())),
            "issuer" => Some(Value::string(state.issuer.as_str())),
            "serialnumber" => Some(Value::string(state.serial.as_str())),
            "thumbprint" => Some(Value::string(thumbprint(&state.der))),
            "version" => Some(Value::Int32(state.version)),
            "notbefore" => Some(local_time(state.not_before)),
            "notafter" => Some(local_time(state.not_after)),
            "hasprivatekey" => Some(Value::Bool(false)),
            "rawdata" => Some(byte_array(cx, &state.der)),
            "friendlyname" => Some(Value::string("")),
            _ => None,
        })
    }

    /// Calls the method with the name on the object.
    fn obj_call(
        &self,
        obj: &BclObject,
        name: &str,
        args: &[Value],
        cx: &mut dyn CallContext,
    ) -> MemberResult {
        let Some(state) = obj.data::<CertData>() else {
            return Ok(None);
        };
        match (name, args.len()) {
            ("getrawcertdata" | "export", 0 | 1) => Ok(Some(byte_array(cx, &state.der))),
            ("getcerthashstring", 0) => Ok(Some(Value::string(thumbprint(&state.der)))),
            ("getserialnumberstring", 0) => Ok(Some(Value::string(state.serial.as_str()))),
            _ => Ok(None),
        }
    }

    /// Returns the text of the object.
    fn obj_text(&self, obj: &BclObject, _cx: &mut dyn CallContext) -> String {
        obj.data::<CertData>()
            .map(|state| state.subject.clone())
            .unwrap_or_default()
    }

    /// Returns the descriptions of the instance members.
    fn instance_members(&self) -> Vec<MemberInfo> {
        defs(
            &[
                ("GetRawCertData", "byte[] GetRawCertData()"),
                ("GetCertHashString", "string GetCertHashString()"),
                ("GetSerialNumberString", "string GetSerialNumberString()"),
                ("Dispose", "void Dispose()"),
                ("Subject", "string Subject {get;}"),
                ("Issuer", "string Issuer {get;}"),
                ("SerialNumber", "string SerialNumber {get;}"),
                ("Thumbprint", "string Thumbprint {get;}"),
                ("Version", "int Version {get;}"),
                ("NotBefore", "datetime NotBefore {get;}"),
                ("NotAfter", "datetime NotAfter {get;}"),
                ("HasPrivateKey", "bool HasPrivateKey {get;}"),
                ("RawData", "byte[] RawData {get;}"),
                ("FriendlyName", "string FriendlyName {get;}"),
            ],
            false,
        )
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
