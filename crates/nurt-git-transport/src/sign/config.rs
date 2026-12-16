// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-transport::sign::config
// Responsibility:   Signing and verification settings from the Git configuration, the Nurt configuration and the environment.
// Dependencies:     bstr, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Signing and verification settings from the Git configuration, the Nurt
//! configuration and the environment.

use std::path::{Path, PathBuf};

use bstr::ByteSlice;
use nurt_contracts::config::OpenPgpSource as ConfiguredSource;
use nurt_contracts::env::Os;
use nurt_contracts::error::Result;
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::ExecCtx;

use super::error::{UNSUPPORTED_FORMAT, sign_error};
use super::{OpenPgpSource, SignatureFormat, SigningConfig, VerifyConfig};

const NANOS_PER_SECOND: i128 = 1_000_000_000;

/// Configuration keys naming the program of OpenPGP signatures, in the order
/// of precedence.
const OPENPGP_PROGRAM_KEYS: [&str; 2] = ["gpg.openpgp.program", "gpg.program"];

/// Key naming the program of X.509 signatures.
const X509_PROGRAM_KEY: &str = "gpg.x509.program";

/// Key naming the program of SSH signatures.
const SSH_PROGRAM_KEY: &str = "gpg.ssh.program";

/// Key naming the command that gives the SSH key when none is configured.
const SSH_DEFAULT_KEY_COMMAND_KEY: &str = "gpg.ssh.defaultKeyCommand";

const ENV_GNUPGHOME: &str = "GNUPGHOME";
const ENV_SSH_AUTH_SOCK: &str = "SSH_AUTH_SOCK";
const ENV_GPG_PASSPHRASE_FILE: &str = "NURT_GPG_PASSPHRASE_FILE";
const ENV_SSH_PASSPHRASE_FILE: &str = "NURT_SSH_KEY_PASSPHRASE_FILE";
const WINDOWS_SSH_AGENT_PIPE: &str = r"\\.\pipe\openssh-ssh-agent";

impl SigningConfig {
    /// Empty settings for `format`: no key named, sources `agent` then
    /// `key_file`, creation time `created` (seconds since the Unix epoch).
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_git_transport::sign::{OpenPgpSource, SignatureFormat, SigningConfig};
    ///
    /// let config = SigningConfig::new(SignatureFormat::Openpgp, 1_767_225_600);
    /// assert_eq!(config.openpgp_sources, [OpenPgpSource::Agent, OpenPgpSource::KeyFile]);
    /// assert!(config.signing_key.is_none());
    /// ```
    /// The example shows the use of `new`.
    #[must_use]
    pub fn new(format: SignatureFormat, created: i64) -> Self {
        Self {
            format,
            signing_key: None,
            default_identity: None,
            openpgp_sources: vec![OpenPgpSource::Agent, OpenPgpSource::KeyFile],
            key_file: None,
            passphrase_file: None,
            ssh_passphrase_file: None,
            gnupg_home: None,
            gpg_program: None,
            ssh_program: None,
            ssh_default_key_command: None,
            x509_program: None,
            ssh_auth_sock: None,
            home: None,
            work_dir: None,
            created,
            ignored_settings: Vec::new(),
        }
    }

    /// Settings for signing an object of the repository whose configuration
    /// is `git`, on behalf of `identity` (`Name <email>` of the committer or
    /// tagger).
    ///
    /// Reads `gpg.format` and `user.signingKey` from `git`, the key
    /// `git.signing.key_file` from the Nurt configuration of `ctx`, the
    /// variables `GNUPGHOME`, `SSH_AUTH_SOCK`, `NURT_GPG_PASSPHRASE_FILE` and
    /// `NURT_SSH_KEY_PASSPHRASE_FILE` from the host of `ctx`, and the time
    /// from its clock. `gpg.openpgp.program` or `gpg.program` names the
    /// program of OpenPGP signatures, `gpg.x509.program` the program of X.509
    /// signatures (`gpgsm` by default), `gpg.ssh.program` the program of SSH
    /// signatures (`ssh-keygen`; without it the signature is made in process)
    /// and `gpg.ssh.defaultKeyCommand` the command that names the SSH key
    /// when `user.signingKey` is not set. A key of a program that the format
    /// does not use is listed in
    /// [`ignored_settings`](SigningConfig::ignored_settings).
    ///
    /// # Errors
    ///
    /// `E_GIT_SIGN` with the problem `unsupported_format` when `gpg.format`
    /// is not `openpgp`, `ssh` or `x509`.
    pub fn resolve(git: &gix::config::File, ctx: &ExecCtx, identity: Option<&str>) -> Result<Self> {
        let format = format_of(git)?;
        let env = Env::new(ctx);
        let mut config = Self::new(format, now_seconds(ctx));
        config.home = Some(env.home.clone());
        config.signing_key = git
            .string("user.signingKey")
            .map(|value| value.to_str_lossy().trim().to_owned())
            .filter(|value| !value.is_empty());
        config.default_identity = identity.map(str::to_owned);
        config.key_file = ctx
            .config()
            .git
            .signing
            .key_file
            .as_deref()
            .map(|path| expand_home(path, &env.home));
        config.openpgp_sources = openpgp_sources(ctx.config().git.signing.openpgp_source);
        config.passphrase_file = env.path(ENV_GPG_PASSPHRASE_FILE);
        config.ssh_passphrase_file = env.path(ENV_SSH_PASSPHRASE_FILE);
        config.gnupg_home = env.gnupg_home();
        config.ssh_auth_sock = env.ssh_auth_sock();
        config.gpg_program = openpgp_program(git);
        config.x509_program = program_of(git, X509_PROGRAM_KEY);
        config.ssh_program = program_of(git, SSH_PROGRAM_KEY);
        config.ssh_default_key_command = program_of(git, SSH_DEFAULT_KEY_COMMAND_KEY);
        let unused = |key: &str, used: bool| !used && git.string(key).is_some();
        let mut ignored: Vec<String> = Vec::new();
        for key in OPENPGP_PROGRAM_KEYS {
            if unused(key, format == SignatureFormat::Openpgp) {
                ignored.push(key.to_owned());
            }
        }
        if unused(X509_PROGRAM_KEY, format == SignatureFormat::X509) {
            ignored.push(X509_PROGRAM_KEY.to_owned());
        }
        for key in [SSH_PROGRAM_KEY, SSH_DEFAULT_KEY_COMMAND_KEY] {
            if unused(key, format == SignatureFormat::Ssh) {
                ignored.push(key.to_owned());
            }
        }
        config.ignored_settings = ignored;
        Ok(config)
    }
}

impl SigningConfig {
    /// Resolves relative key paths against `dir`, the root of the working
    /// tree.
    #[must_use]
    pub fn in_work_dir(mut self, dir: &Path) -> Self {
        self.work_dir = Some(dir.to_path_buf());
        self
    }

    /// Path of the key named by `user.signingKey`: `~/` expanded, a relative
    /// path taken from the working tree root.
    pub(crate) fn key_path(&self, spec: &str) -> PathBuf {
        let expanded = self
            .home
            .as_deref()
            .map_or_else(|| PathBuf::from(spec), |home| expand_home(spec, home));
        match &self.work_dir {
            Some(dir) => dir.join(expanded),
            None => expanded,
        }
    }

    /// Notable entry `signing_program_ignored` when the configuration names
    /// signing programs that the format of the signature does not use;
    /// `None` otherwise.
    #[must_use]
    pub fn ignored_programs_note(&self) -> Option<NotableEntry> {
        if self.ignored_settings.is_empty() {
            return None;
        }
        let mut entry = NotableEntry::new(Notable::SigningProgramIgnored);
        entry.count = u64::try_from(self.ignored_settings.len()).ok();
        entry.detail = Some(format!(
            "the format `{}` runs no such program; ignored {}",
            self.format,
            self.ignored_settings.join(", ")
        ));
        Some(entry)
    }
}

impl VerifyConfig {
    /// Resolves relative file paths against `dir`, the root of the working
    /// tree.
    #[must_use]
    pub fn in_work_dir(mut self, dir: &Path) -> Self {
        let absolute = |path: PathBuf| dir.join(path);
        self.allowed_signers_file = self.allowed_signers_file.map(absolute);
        self.revocation_file = self.revocation_file.map(absolute);
        self.public_key_files = self.public_key_files.into_iter().map(absolute).collect();
        self
    }

    /// Settings for verifying objects of the repository whose configuration
    /// is `git`.
    ///
    /// Reads `gpg.ssh.allowedSignersFile` and `gpg.ssh.revocationFile` from
    /// `git`, the key file `git.signing.key_file` from the Nurt
    /// configuration, `GNUPGHOME` from the host of `ctx` and the UTC offset
    /// of the host time zone at the current time.
    #[must_use]
    pub fn resolve(git: &gix::config::File, ctx: &ExecCtx) -> Self {
        let env = Env::new(ctx);
        let path_of = |key: &str| {
            git.string(key)
                .map(|value| value.to_str_lossy().trim().to_owned())
                .filter(|value| !value.is_empty())
                .map(|value| expand_home(&value, &env.home))
        };
        Self {
            gnupg_home: env.gnupg_home(),
            gpg_program: openpgp_program(git),
            public_key_files: ctx
                .config()
                .git
                .signing
                .key_file
                .as_deref()
                .map(|path| expand_home(path, &env.home))
                .into_iter()
                .collect(),
            allowed_signers_file: path_of("gpg.ssh.allowedSignersFile"),
            revocation_file: path_of("gpg.ssh.revocationFile"),
            signed_at: None,
            utc_offset: utc_offset(&ctx.host().info().timezone, now_seconds(ctx)),
        }
    }
}

/// The non-empty value of the configuration key `key`.
fn program_of(git: &gix::config::File, key: &str) -> Option<String> {
    git.string(key)
        .map(|value| value.to_str_lossy().trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// The program of OpenPGP signatures named by the Git configuration.
fn openpgp_program(git: &gix::config::File) -> Option<String> {
    OPENPGP_PROGRAM_KEYS.iter().find_map(|key| {
        git.string(*key)
            .map(|value| value.to_str_lossy().trim().to_owned())
            .filter(|value| !value.is_empty())
    })
}

/// Returns the OpenPGP sources for the configured source.
fn openpgp_sources(configured: Option<ConfiguredSource>) -> Vec<OpenPgpSource> {
    match configured {
        Some(ConfiguredSource::GpgAgent) => vec![OpenPgpSource::Agent],
        Some(ConfiguredSource::KeyFile) => vec![OpenPgpSource::KeyFile],
        _ => vec![OpenPgpSource::Agent, OpenPgpSource::KeyFile],
    }
}

/// Returns the signature format of the configuration.
fn format_of(git: &gix::config::File) -> Result<SignatureFormat> {
    let Some(value) = git.string("gpg.format") else {
        return Ok(SignatureFormat::Openpgp);
    };
    match gix_object::signature::Format::parse(value.as_bstr()) {
        Ok(gix_object::signature::Format::OpenPgp) => Ok(SignatureFormat::Openpgp),
        Ok(gix_object::signature::Format::Ssh) => Ok(SignatureFormat::Ssh),
        Ok(gix_object::signature::Format::X509) => Ok(SignatureFormat::X509),
        Err(_) => Err(sign_error(
            UNSUPPORTED_FORMAT,
            format!(
                "`gpg.format` has the unknown value `{}`; use `openpgp`, `ssh` or `x509`",
                value.to_str_lossy()
            ),
        )),
    }
}

/// Returns the current time in seconds.
fn now_seconds(ctx: &ExecCtx) -> i64 {
    i64::try_from(ctx.clock().now().0 / NANOS_PER_SECOND).unwrap_or(i64::MAX)
}

/// Returns the offset of the time zone from UTC at the time; the zone is a
/// name of the time zone database or a rule of POSIX.
fn utc_offset(timezone: &str, at: i64) -> i32 {
    let Ok(zone) =
        jiff::tz::TimeZone::get(timezone).or_else(|_| jiff::tz::TimeZone::posix(timezone))
    else {
        return 0;
    };
    jiff::Timestamp::from_second(at).map_or(0, |instant| zone.to_offset(instant).seconds())
}

/// Expands a leading `~/` (or `~\` on Windows) to `home`, as Git does for
/// key paths.
pub(crate) fn expand_home(path: &str, home: &Path) -> PathBuf {
    if path == "~" {
        return home.to_path_buf();
    }
    path.strip_prefix("~/")
        .or_else(|| cfg!(windows).then(|| path.strip_prefix("~\\")).flatten())
        .map_or_else(|| PathBuf::from(path), |rest| home.join(rest))
}

struct Env<'a> {
    ctx: &'a ExecCtx,
    home: PathBuf,
}

impl<'a> Env<'a> {
    /// Creates the environment reader of the execution context.
    fn new(ctx: &'a ExecCtx) -> Self {
        Self {
            ctx,
            home: ctx.host().info().home.clone(),
        }
    }

    /// Returns the value of the environment variable.
    fn var(&self, name: &str) -> Option<String> {
        self.ctx
            .host()
            .env_var(name)
            .map(|value| value.to_string_lossy().into_owned())
            .filter(|value| !value.is_empty())
    }

    /// Returns the path of the environment variable with the home directory expanded.
    fn path(&self, name: &str) -> Option<PathBuf> {
        self.var(name).map(|value| expand_home(&value, &self.home))
    }

    /// The directory of GnuPG that the environment names with `GNUPGHOME`;
    /// `None` leaves the choice to the program, which knows its default and
    /// may be a wrapper of `gpg.program` that sets `GNUPGHOME` itself.
    fn gnupg_home(&self) -> Option<PathBuf> {
        self.path(ENV_GNUPGHOME)
    }

    /// Returns the path of the socket of the SSH agent.
    fn ssh_auth_sock(&self) -> Option<PathBuf> {
        self.path(ENV_SSH_AUTH_SOCK).or_else(|| {
            (self.ctx.host().info().os == Os::Windows)
                .then(|| PathBuf::from(WINDOWS_SSH_AGENT_PIPE))
        })
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
