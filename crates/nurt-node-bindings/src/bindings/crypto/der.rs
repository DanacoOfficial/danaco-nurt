// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/crypto/der.rs
// Responsibility:   A small reader and writer of DER, the encoding of the key, signature and certificate structures of the crypto binding.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! DER (X.690) for the structures of the crypto binding.
//!
//! The reader walks tag-length-value elements of definite length, which is
//! all that DER allows; the writer builds the same elements. The key formats
//! (PKCS#1, PKCS#8, SPKI, SEC1, PBES2), the ECDSA signature and the
//! parameters of RSA-PSS are written with these primitives in the modules of
//! the binding.

/// The tag of an INTEGER.
pub(crate) const INTEGER: u8 = 0x02;
/// The tag of a BIT STRING.
pub(crate) const BIT_STRING: u8 = 0x03;
/// The tag of an OCTET STRING.
pub(crate) const OCTET_STRING: u8 = 0x04;
/// The tag of a NULL.
pub(crate) const NULL: u8 = 0x05;
/// The tag of an OBJECT IDENTIFIER.
pub(crate) const OID: u8 = 0x06;
/// The tag of a SEQUENCE.
pub(crate) const SEQUENCE: u8 = 0x30;

/// A failure to read DER.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DerError;

/// A result of reading DER.
pub(crate) type DerResult<T> = Result<T, DerError>;

/// A cursor over DER elements.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    /// A reader of the elements of `bytes`.
    pub(crate) fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { rest: bytes }
    }

    /// `true` when no element is left.
    pub(crate) fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }

    /// The tag of the next element.
    pub(crate) fn peek_tag(&self) -> Option<u8> {
        self.rest.first().copied()
    }

    /// The next element: its tag, its content and the whole encoding.
    pub(crate) fn any(&mut self) -> DerResult<(u8, &'a [u8], &'a [u8])> {
        let tag = *self.rest.first().ok_or(DerError)?;
        let first = *self.rest.get(1).ok_or(DerError)?;
        let (length, header) = if first < 0x80 {
            (usize::from(first), 2)
        } else {
            let count = usize::from(first & 0x7f);
            if count == 0 || count > 4 {
                return Err(DerError);
            }
            let bytes = self.rest.get(2..2 + count).ok_or(DerError)?;
            let length = bytes
                .iter()
                .fold(0_usize, |acc, byte| (acc << 8) | usize::from(*byte));
            (length, 2 + count)
        };
        let end = header.checked_add(length).ok_or(DerError)?;
        let whole = self.rest.get(..end).ok_or(DerError)?;
        let content = whole.get(header..).ok_or(DerError)?;
        self.rest = self.rest.get(end..).ok_or(DerError)?;
        Ok((tag, content, whole))
    }

    /// The content of the next element, which must have the tag `tag`.
    pub(crate) fn expect_tag(&mut self, tag: u8) -> DerResult<&'a [u8]> {
        let (found, content, _) = self.any()?;
        if found == tag {
            Ok(content)
        } else {
            Err(DerError)
        }
    }

    /// A reader of the content of the next SEQUENCE.
    pub(crate) fn sequence(&mut self) -> DerResult<Reader<'a>> {
        Ok(Reader::new(self.expect_tag(SEQUENCE)?))
    }

    /// The bytes of the next INTEGER without the leading zero of a positive
    /// number.
    pub(crate) fn unsigned(&mut self) -> DerResult<&'a [u8]> {
        let content = self.expect_tag(INTEGER)?;
        Ok(strip_zeros(content))
    }

    /// The next INTEGER as a small number.
    pub(crate) fn small(&mut self) -> DerResult<u64> {
        let content = self.expect_tag(INTEGER)?;
        if content.len() > 8 || content.first().is_some_and(|byte| byte & 0x80 != 0) {
            return Err(DerError);
        }
        Ok(content
            .iter()
            .fold(0_u64, |acc, byte| (acc << 8) | u64::from(*byte)))
    }

    /// The next OBJECT IDENTIFIER in dotted form.
    pub(crate) fn oid(&mut self) -> DerResult<String> {
        oid_to_string(self.expect_tag(OID)?)
    }

    /// The bits of the next BIT STRING, which must have no unused bits.
    pub(crate) fn bit_string(&mut self) -> DerResult<&'a [u8]> {
        let content = self.expect_tag(BIT_STRING)?;
        match content.split_first() {
            Some((0, bits)) => Ok(bits),
            _ => Err(DerError),
        }
    }

    /// The content of the next element when it has the context tag
    /// `[number]` (constructed); `None` when the next element has another tag.
    pub(crate) fn context(&mut self, number: u8) -> DerResult<Option<&'a [u8]>> {
        if self.peek_tag() == Some(0xa0 | number) {
            Ok(Some(self.any()?.1))
        } else {
            Ok(None)
        }
    }
}

/// `bytes` without leading zero bytes, keeping one byte for zero.
pub(crate) fn strip_zeros(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|byte| *byte != 0)
        .unwrap_or(bytes.len().saturating_sub(1));
    bytes.get(start.min(bytes.len())..).unwrap_or_default()
}

/// The dotted form of the content of an OBJECT IDENTIFIER.
pub(crate) fn oid_to_string(content: &[u8]) -> DerResult<String> {
    let mut arcs: Vec<u64> = Vec::new();
    let mut value = 0_u64;
    for byte in content {
        value = value.checked_mul(128).ok_or(DerError)? | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            if arcs.is_empty() {
                let first = (value / 40).min(2);
                arcs.push(first);
                arcs.push(value - first * 40);
            } else {
                arcs.push(value);
            }
            value = 0;
        }
    }
    if arcs.is_empty() {
        return Err(DerError);
    }
    Ok(arcs
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join("."))
}

/// The content of an OBJECT IDENTIFIER for its dotted form.
pub(crate) fn oid_content(dotted: &str) -> Vec<u8> {
    let arcs: Vec<u64> = dotted
        .split('.')
        .filter_map(|arc| arc.parse().ok())
        .collect();
    let mut out = Vec::new();
    let mut push = |mut value: u64| {
        let mut groups = vec![(value & 0x7f) as u8];
        value >>= 7;
        while value > 0 {
            groups.push(((value & 0x7f) as u8) | 0x80);
            value >>= 7;
        }
        groups.reverse();
        out.extend_from_slice(&groups);
    };
    if let [first, second, rest @ ..] = arcs.as_slice() {
        push(*first * 40 + *second);
        for arc in rest {
            push(*arc);
        }
    }
    out
}

/// An element with the tag `tag` and the content `content`.
pub(crate) fn element(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let length = content.len();
    if length < 0x80 {
        out.push(num_traits::AsPrimitive::<u8>::as_(length));
    } else {
        let bytes: Vec<u8> = length
            .to_be_bytes()
            .iter()
            .copied()
            .skip_while(|byte| *byte == 0)
            .collect();
        out.push(0x80 | num_traits::AsPrimitive::<u8>::as_(bytes.len()));
        out.extend_from_slice(&bytes);
    }
    out.extend_from_slice(content);
    out
}

/// A SEQUENCE of already encoded elements.
pub(crate) fn sequence(parts: &[&[u8]]) -> Vec<u8> {
    element(SEQUENCE, &parts.concat())
}

/// A non-negative INTEGER from big-endian bytes.
pub(crate) fn unsigned(bytes: &[u8]) -> Vec<u8> {
    let trimmed = strip_zeros(bytes);
    let mut content = Vec::with_capacity(trimmed.len() + 1);
    if trimmed.is_empty() {
        content.push(0);
    } else {
        if trimmed.first().is_some_and(|byte| byte & 0x80 != 0) {
            content.push(0);
        }
        content.extend_from_slice(trimmed);
    }
    element(INTEGER, &content)
}

/// A small non-negative INTEGER.
pub(crate) fn small(value: u64) -> Vec<u8> {
    unsigned(&value.to_be_bytes())
}

/// An OBJECT IDENTIFIER.
pub(crate) fn oid(dotted: &str) -> Vec<u8> {
    element(OID, &oid_content(dotted))
}

/// A BIT STRING without unused bits.
pub(crate) fn bit_string(bits: &[u8]) -> Vec<u8> {
    let mut content = Vec::with_capacity(bits.len() + 1);
    content.push(0);
    content.extend_from_slice(bits);
    element(BIT_STRING, &content)
}

/// An OCTET STRING.
pub(crate) fn octet_string(bytes: &[u8]) -> Vec<u8> {
    element(OCTET_STRING, bytes)
}

/// A NULL.
pub(crate) fn null() -> Vec<u8> {
    vec![NULL, 0]
}

/// A constructed element with the context tag `[number]`.
pub(crate) fn context(number: u8, content: &[u8]) -> Vec<u8> {
    element(0xa0 | number, content)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: object identifiers round trip.
    #[test]
    fn object_identifiers_round_trip() {
        for dotted in [
            "1.2.840.113549.1.1.1",
            "1.3.101.112",
            "2.16.840.1.101.3.4.2.1",
            "1.3.132.0.35",
        ] {
            let encoded = oid(dotted);
            let mut reader = Reader::new(&encoded);
            assert_eq!(reader.oid().unwrap(), dotted);
        }
    }

    /// Covers the case: integers keep their sign bit clear.
    #[test]
    fn integers_keep_their_sign_bit_clear() {
        assert_eq!(unsigned(&[0x80]), vec![INTEGER, 2, 0, 0x80]);
        assert_eq!(unsigned(&[0, 0, 5]), vec![INTEGER, 1, 5]);
        assert_eq!(unsigned(&[]), vec![INTEGER, 1, 0]);
        let long = vec![0x11_u8; 300];
        let encoded = unsigned(&long);
        let mut reader = Reader::new(&encoded);
        assert_eq!(reader.unsigned().unwrap(), &long[..]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
