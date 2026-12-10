// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-transport::sign::mode
// Responsibility:   The `sign` parameter of the commands that create commits, and the one path that signs them.
// Dependencies:     gix_hash, gix_object, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `sign` parameter of the commands that create commits (`git.commit`,
//! `git.merge`, `git.rebase` and `git.pull`), and the one path that signs
//! them.
//!
//! `sign: auto` follows `commit.gpgSign`, `sign: true` signs and `sign:
//! false` does not, as `git commit --gpg-sign` and `--no-gpg-sign` do. A
//! [`CommitSigning`] is prepared once for a call, with the key settings of
//! the repository, and signs every commit that the call creates: an object
//! built in memory ([`CommitSigning::sign_commit`]) or the raw bytes of a
//! replayed commit ([`CommitSigning::sign_raw`]).

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use bstr::{BString, ByteSlice};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::{BoundArgs, ExecCtx};
use nurt_contracts::value::Value;

use super::object::sign_commit;
use super::{ProgramSigner, Signer, SigningConfig};

/// Name of the parameter in the catalog.
const PARAMETER: &str = "sign";

/// Configuration key of the default for commits.
const COMMIT_KEY: &str = "commit.gpgSign";

/// Whether a command signs the commits it creates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SignMode {
    /// As `commit.gpgSign` says. This is the default.
    #[default]
    Auto,
    /// Sign.
    True,
    /// Do not sign, whatever the configuration says.
    False,
}

impl SignMode {
    /// The word that names the mode in a call.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::True => "true",
            Self::False => "false",
        }
    }

    /// The mode that a value of the parameter names: `true`, `false` or the
    /// word `auto`.
    #[must_use]
    pub fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Bool(true) => Some(Self::True),
            Value::Bool(false) => Some(Self::False),
            Value::Enum(word) | Value::Text(word) => match word.as_str() {
                "auto" => Some(Self::Auto),
                "true" => Some(Self::True),
                "false" => Some(Self::False),
                _ => None,
            },
            _ => None,
        }
    }

    /// The mode of the parameter `sign` of a call: `auto` when it is absent.
    ///
    /// # Errors
    ///
    /// `E_INVALID_VALUE` when the value is none of `auto`, `true` and
    /// `false`.
    pub fn of_args(args: &BoundArgs) -> Result<Self> {
        match args.value(PARAMETER) {
            None | Some(Value::Null) => Ok(Self::Auto),
            Some(value) => Self::from_value(value).ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidValue,
                    "`sign` is `auto`, `true` or `false`",
                )
                .with_problem("invalid_sign")
            }),
        }
    }

    /// The mode of an optional flag: `None` is `auto`.
    #[must_use]
    pub fn of_flag(flag: Option<bool>) -> Self {
        match flag {
            None => Self::Auto,
            Some(true) => Self::True,
            Some(false) => Self::False,
        }
    }

    /// Whether the commits are signed, given the Git configuration of the
    /// repository.
    #[must_use]
    pub fn signs(self, git: &gix::config::File) -> bool {
        match self {
            Self::True => true,
            Self::False => false,
            Self::Auto => git.string(COMMIT_KEY).is_some_and(|value| {
                matches!(
                    value.to_str_lossy().trim().to_ascii_lowercase().as_str(),
                    "true" | "yes" | "on" | "1"
                )
            }),
        }
    }
}

/// Whether a call with `mode` signs the commits it creates in the repository
/// whose configuration is `git`.
#[must_use]
pub fn resolve_commit_signing(mode: SignMode, git: &gix::config::File) -> bool {
    mode.signs(git)
}

/// The signing of the commits that one call creates.
#[derive(Clone)]
pub struct CommitSigning {
    kind: Kind,
}

#[derive(Clone)]
enum Kind {
    /// A signer and the settings of the key.
    Live {
        signer: Arc<dyn Signer>,
        config: Box<SigningConfig>,
    },
    /// A preview: no program is run, the notes say that the commits would be
    /// signed.
    Preview,
}

impl fmt::Debug for CommitSigning {
    /// Writes the description of the mode to the formatter.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            Kind::Live { config, .. } => formatter
                .debug_struct("CommitSigning")
                .field("format", &config.format)
                .finish_non_exhaustive(),
            Kind::Preview => formatter.write_str("CommitSigning(preview)"),
        }
    }
}

impl CommitSigning {
    /// The signing for a call, or `None` when `mode` does not sign.
    ///
    /// `git` is the Git configuration of the repository, `workdir` the root of
    /// its working tree and `identity` the committer as `Name <email>`. A
    /// preview runs no program.
    ///
    /// # Errors
    ///
    /// `E_GIT_SIGN` with the problem `unsupported_format` when `gpg.format`
    /// is unknown.
    pub fn for_call(
        mode: SignMode,
        git: &gix::config::File,
        ctx: &ExecCtx,
        workdir: Option<&Path>,
        identity: &str,
    ) -> Result<Option<Self>> {
        if !mode.signs(git) {
            return Ok(None);
        }
        if ctx.options().preview == Some(true) {
            return Ok(Some(Self {
                kind: Kind::Preview,
            }));
        }
        let mut config = SigningConfig::resolve(git, ctx, Some(identity))?;
        if let Some(workdir) = workdir {
            config = config.in_work_dir(workdir);
        }
        let signer: Arc<dyn Signer> = ctx
            .extensions()
            .get::<dyn Signer>()
            .unwrap_or_else(|| Arc::new(ProgramSigner::from_ctx(ctx)));
        Ok(Some(Self {
            kind: Kind::Live {
                signer,
                config: Box::new(config),
            },
        }))
    }

    /// The signing that makes SSH signatures with the fixed key of the tests,
    /// which it writes as a key file in `dir`.
    #[cfg(any(test, feature = "testutil"))]
    #[must_use]
    #[allow(
        clippy::panic,
        reason = "a helper of tests: a key that cannot be made stops the test"
    )]
    /// Builds the signing mode of the test key in the directory.
    pub fn for_tests(dir: &Path) -> Self {
        let key = dir.join("id_signing");
        let private = ssh_key::PrivateKey::new(
            ssh_key::private::KeypairData::from(ssh_key::private::Ed25519Keypair::from_seed(
                &[7; 32],
            )),
            "test@example.test",
        )
        .unwrap_or_else(|error| panic!("the key of the tests: {error:?}"));
        let pem = private
            .to_openssh(ssh_key::LineEnding::LF)
            .unwrap_or_else(|error| panic!("encode the key: {error:?}"));
        std::fs::write(&key, pem.as_bytes())
            .unwrap_or_else(|error| panic!("write the key: {error:?}"));
        let mut config = SigningConfig::new(super::SignatureFormat::Ssh, 1_767_225_600);
        config.signing_key = Some(key.to_string_lossy().into_owned());
        Self {
            kind: Kind::Live {
                signer: Arc::new(super::BuiltinSigner),
                config: Box::new(config),
            },
        }
    }

    /// Signs `commit`; returns the key that signed, or `None` in a preview.
    ///
    /// # Errors
    ///
    /// The errors of [`Signer::sign`](super::Signer::sign).
    pub fn sign_commit(&self, commit: &mut gix_object::Commit) -> Result<Option<String>> {
        match &self.kind {
            Kind::Preview => Ok(None),
            Kind::Live { signer, config } => {
                sign_commit(commit, signer.as_ref(), config).map(|signature| Some(signature.key))
            }
        }
    }

    /// The raw bytes `data` of a commit object with the header of the
    /// signature added, as `git rebase --gpg-sign` writes a replayed commit:
    /// the author, the committer and the message stay as they are. Returns
    /// the key that signed, or `None` in a preview, with `data` unchanged.
    ///
    /// # Errors
    ///
    /// The errors of [`Signer::sign`](super::Signer::sign).
    pub fn sign_raw(
        &self,
        data: &[u8],
        hash_kind: gix_hash::Kind,
    ) -> Result<(Vec<u8>, Option<String>)> {
        let Kind::Live { signer, config } = &self.kind else {
            return Ok((data.to_vec(), None));
        };
        let signature = signer.sign(data, config)?;
        let field = gix_object::commit::signature_field_name(hash_kind);
        Ok((
            with_signature_header(data, field, &signature.armored),
            Some(signature.key),
        ))
    }

    /// The notes of a call that signed `count` commits: `signed` with the
    /// key, and the note of the settings of programs that the format does not
    /// use.
    #[must_use]
    pub fn notes(&self, key: Option<&str>, count: u64) -> Vec<NotableEntry> {
        let mut entry = NotableEntry::new(Notable::Signed);
        entry.count = Some(count);
        let mut notes = Vec::new();
        match (&self.kind, key) {
            (Kind::Live { config, .. }, Some(key)) => {
                entry.detail = Some(format!("signed with key {key}"));
                notes.push(entry);
                notes.extend(config.ignored_programs_note());
            }
            (Kind::Preview, _) => {
                entry.detail = Some("the commits would be signed".to_owned());
                notes.push(entry);
            }
            (Kind::Live { .. }, None) => {}
        }
        notes
    }
}

/// `data` with the header `field` of the signature `armored` placed after the
/// other headers: the first line holds the field name, the other lines are
/// continuation lines that start with a space.
fn with_signature_header(data: &[u8], field: &str, armored: &[u8]) -> Vec<u8> {
    let end = data
        .windows(2)
        .position(|pair| pair == b"\n\n")
        .map_or(data.len(), |position| position + 1);
    let mut header = BString::from(field);
    header.push(b' ');
    let text = armored.strip_suffix(b"\n").unwrap_or(armored);
    for (index, line) in text.split(|byte| *byte == b'\n').enumerate() {
        if index > 0 {
            header.push(b' ');
        }
        header.extend_from_slice(line);
        header.push(b'\n');
    }
    let mut signed = Vec::with_capacity(data.len() + header.len());
    let (head, tail) = data.split_at_checked(end).unwrap_or((data, &[]));
    signed.extend_from_slice(head);
    signed.extend_from_slice(&header);
    signed.extend_from_slice(tail);
    signed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the modes of a call are the words and the booleans.
    #[test]
    fn the_modes_of_a_call_are_the_words_and_the_booleans() {
        assert_eq!(
            SignMode::from_value(&Value::Bool(true)),
            Some(SignMode::True)
        );
        assert_eq!(
            SignMode::from_value(&Value::Bool(false)),
            Some(SignMode::False)
        );
        assert_eq!(
            SignMode::from_value(&Value::Enum("auto".to_owned())),
            Some(SignMode::Auto)
        );
        assert_eq!(SignMode::from_value(&Value::Enum("maybe".to_owned())), None);
        assert_eq!(SignMode::of_flag(None), SignMode::Auto);
        assert_eq!(SignMode::of_flag(Some(false)), SignMode::False);
        assert_eq!(SignMode::True.word(), "true");
    }

    /// Covers the case: auto follows the configuration and the others do not.
    #[test]
    fn auto_follows_the_configuration_and_the_others_do_not() {
        let on = gix::config::File::try_from("[commit]\n\tgpgSign = true\n").unwrap();
        let off = gix::config::File::try_from("[commit]\n\tgpgSign = false\n").unwrap();
        let none = gix::config::File::try_from("").unwrap();
        assert!(SignMode::Auto.signs(&on));
        assert!(!SignMode::Auto.signs(&off));
        assert!(!SignMode::Auto.signs(&none));
        assert!(SignMode::True.signs(&off));
        assert!(!SignMode::False.signs(&on));
        assert!(resolve_commit_signing(SignMode::Auto, &on));
    }

    /// Covers the case: the signature goes after the headers and before the message.
    #[test]
    fn the_signature_goes_after_the_headers_and_before_the_message() {
        let data = b"tree 4b825dc642cb6eb9a060e54bf8d69288fbee4904\nauthor A <a@e.test> 1 +0000\ncommitter A <a@e.test> 1 +0000\n\nmessage\n\nmore\n";
        let armored = b"-----BEGIN SSH SIGNATURE-----\nAAAA\n\nBBBB\n-----END SSH SIGNATURE-----\n";
        let signed = with_signature_header(data, "gpgsig", armored);
        let text = String::from_utf8(signed).unwrap();
        assert!(text.contains(
            "committer A <a@e.test> 1 +0000\ngpgsig -----BEGIN SSH SIGNATURE-----\n AAAA\n \n BBBB\n -----END SSH SIGNATURE-----\n\nmessage\n\nmore\n"
        ));
    }

    /// Covers the case: a commit without a message still gets the header in the headers.
    #[test]
    fn a_commit_without_a_message_still_gets_the_header_in_the_headers() {
        let data = b"tree 4b825dc642cb6eb9a060e54bf8d69288fbee4904\n";
        let signed = with_signature_header(data, "gpgsig", b"sig\n");
        assert_eq!(
            String::from_utf8(signed).unwrap(),
            "tree 4b825dc642cb6eb9a060e54bf8d69288fbee4904\ngpgsig sig\n"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
