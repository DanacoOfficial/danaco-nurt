// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-transport::sign::external
// Responsibility:   SSH and X.509 signatures made by the programs that the Git configuration names.
// Dependencies:     nurt_contracts, openpgp, sshsig
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-06
// License:          see the LICENSE file or https://www.danaco-group.pl

//! SSH and X.509 signatures made by the programs that the Git configuration
//! names.
//!
//! `gpg.ssh.program` (`ssh-keygen`) runs as Git runs it, `-Y sign -n git -f
//! <key> <file>`, with `-U` for a key given as a literal; without that setting
//! the SSH signature is made in process. `gpg.ssh.defaultKeyCommand` names the
//! key when `user.signingKey` is not set: the first line of its output that
//! holds a public key. `gpg.x509.program` (`gpgsm` by default) runs with the
//! arguments `--status-fd=2 -bsau <key>`, the payload on standard input.

use std::borrow::Cow;

use nurt_contracts::error::Result;

use super::error::{
    io_error, key_locked, no_key, program_failed, program_unavailable, unsupported_format,
};
use super::openpgp::{
    Runner, armored_lf, execute_with_home, key_spec, path_arg, program_dir, scratch_dir,
    sign_failure, statuses,
};
use super::{KeySource, Signature, SignatureFormat, SigningConfig, sshsig};

/// Program used for X.509 signatures when the configuration names none.
const DEFAULT_X509_PROGRAM: &str = "gpgsm";

/// Prefix that marks a key given as a literal public key.
const LITERAL_PREFIX: &str = "key::";

/// Beginnings of the public key lines that `ssh-keygen` writes.
const KEY_TYPES: [&str; 3] = ["ssh-", "ecdsa-", "sk-"];

/// Header of a PEM signature of GnuPG for X.509.
const X509_ARMOR_HEADER: &[u8] = b"-----BEGIN SIGNED MESSAGE-----";

/// Makes an SSH signature: with the program of `gpg.ssh.program` when it is
/// named and programs can run, in process otherwise.
pub(crate) fn sign_ssh(
    runner: Option<Runner<'_>>,
    payload: &[u8],
    config: &SigningConfig,
) -> Result<Signature> {
    let mut config = Cow::Borrowed(config);
    if config.signing_key.is_none()
        && let Some(command) = config.ssh_default_key_command.clone()
    {
        let Some(runner) = runner else {
            return Err(program_unavailable(
                "`gpg.ssh.defaultKeyCommand` needs the program service of the console; set `user.signingKey` instead",
            ));
        };
        let key = default_ssh_key(runner, &command, &config)?;
        config.to_mut().signing_key = Some(key);
    }
    match (config.ssh_program.as_deref(), runner) {
        (Some(program), Some(runner)) => sign_ssh_program(runner, program, payload, &config),
        _ => sshsig::sign(payload, &config),
    }
}

/// The key that `gpg.ssh.defaultKeyCommand` names, as `key::<public key>`.
fn default_ssh_key(runner: Runner<'_>, command: &str, config: &SigningConfig) -> Result<String> {
    let words = split_words(command);
    let Some((program, args)) = words.split_first() else {
        return Err(no_key("`gpg.ssh.defaultKeyCommand` is empty"));
    };
    let cwd = config.work_dir.clone().unwrap_or_else(std::env::temp_dir);
    let outcome = execute_with_home(runner, program, args.to_vec(), &cwd, Vec::new(), None)?;
    if outcome.exit_code != Some(0) {
        return Err(program_failed(format!(
            "`gpg.ssh.defaultKeyCommand` (`{command}`) failed with exit code {}",
            outcome
                .exit_code
                .map_or_else(|| "none".to_owned(), |code| code.to_string())
        )));
    }
    let output = String::from_utf8_lossy(&outcome.stdout);
    let line = output
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    if line.starts_with(LITERAL_PREFIX) {
        Ok(line.to_owned())
    } else if KEY_TYPES.iter().any(|prefix| line.starts_with(prefix)) {
        Ok(format!("{LITERAL_PREFIX}{line}"))
    } else {
        Err(no_key(format!(
            "`gpg.ssh.defaultKeyCommand` (`{command}`) printed no public key; its first line must start with `ssh-`, `ecdsa-`, `sk-` or `key::`"
        )))
    }
}

/// Signs with `program -Y sign -n git -f <key> <file>`.
fn sign_ssh_program(
    runner: Runner<'_>,
    program: &str,
    payload: &[u8],
    config: &SigningConfig,
) -> Result<Signature> {
    let Some(spec) = config.signing_key.as_deref() else {
        return Err(no_key(
            "no SSH signing key is configured; set `user.signingKey` to the path of the key or give `gpg.ssh.defaultKeyCommand`",
        ));
    };
    let scratch = scratch_dir()?;
    let buffer = scratch.path().join("payload");
    std::fs::write(&buffer, payload).map_err(|source| io_error(&buffer, &source))?;
    let mut args = vec!["-Y".to_owned(), "sign".to_owned(), "-n".to_owned()];
    args.push(super::sshsig::NAMESPACE.to_owned());
    args.push("-f".to_owned());
    if let Some(literal) = spec.strip_prefix(LITERAL_PREFIX) {
        let key_file = scratch.path().join("key.pub");
        std::fs::write(&key_file, format!("{}\n", literal.trim()))
            .map_err(|source| io_error(&key_file, &source))?;
        args.push(path_arg(&key_file));
        args.push("-U".to_owned());
    } else {
        args.push(path_arg(&config.key_path(spec)));
    }
    args.push(path_arg(&buffer));
    let cwd = program_dir(config, scratch.path());
    let outcome = execute_with_home(runner, program, args, cwd, Vec::new(), None)?;
    let signature_file = scratch.path().join("payload.sig");
    let armored = match std::fs::read(&signature_file) {
        Ok(armored) if outcome.exit_code == Some(0) => armored_lf(&armored),
        _ => {
            let stderr = String::from_utf8_lossy(&outcome.stderr);
            let detail = stderr
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .map_or_else(String::new, |line| format!(": {}", line.trim()));
            let lower = stderr.to_ascii_lowercase();
            let message = format!("`{program}` created no signature{detail}");
            return Err(
                if lower.contains("passphrase") || lower.contains("agent refused") {
                    key_locked(message)
                } else if lower.contains("no such file") || lower.contains("load key") {
                    no_key(message)
                } else {
                    program_failed(message)
                },
            );
        }
    };
    let key = sshsig::fingerprint_of(&armored).unwrap_or_else(|| spec.to_owned());
    Ok(Signature {
        format: SignatureFormat::Ssh,
        armored,
        key,
        source: KeySource::Agent,
    })
}

/// Makes an X.509 signature with `gpg.x509.program` (`gpgsm`).
pub(crate) fn sign_x509(
    runner: Option<Runner<'_>>,
    payload: &[u8],
    config: &SigningConfig,
) -> Result<Signature> {
    let Some(runner) = runner else {
        return Err(unsupported_format(SignatureFormat::X509));
    };
    let program = config
        .x509_program
        .as_deref()
        .unwrap_or(DEFAULT_X509_PROGRAM);
    let key = key_spec(config);
    let mut args = Vec::new();
    if let Some(file) = &config.passphrase_file {
        args.extend([
            "--pinentry-mode".to_owned(),
            "loopback".to_owned(),
            "--passphrase-file".to_owned(),
            path_arg(file),
        ]);
    }
    args.push("--status-fd=2".to_owned());
    args.push("-bsau".to_owned());
    args.push(key.unwrap_or_default().to_owned());
    let scratch = scratch_dir()?;
    let outcome = execute_with_home(
        runner,
        program,
        args,
        program_dir(config, scratch.path()),
        payload.to_vec(),
        config.gnupg_home.as_deref(),
    )?;
    let status = statuses(&outcome.stderr);
    let created = status.iter().find(|(keyword, _)| keyword == "SIG_CREATED");
    let armored = armored_lf(&outcome.stdout);
    match created {
        Some((_, text))
            if outcome.exit_code == Some(0) && armored.starts_with(X509_ARMOR_HEADER) =>
        {
            Ok(Signature {
                format: SignatureFormat::X509,
                armored,
                key: text
                    .split_whitespace()
                    .last()
                    .unwrap_or_default()
                    .to_ascii_uppercase(),
                source: KeySource::Agent,
            })
        }
        _ => Err(sign_failure(program, key, &outcome, &status)),
    }
}

/// Splits a command into words: white space separates them, single and double
/// quotes group, and a backslash inside double quotes escapes the next
/// character. This is the part of the syntax of a shell that a command of
/// `gpg.ssh.defaultKeyCommand` uses.
fn split_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    let mut chars = command.chars();
    while let Some(character) = chars.next() {
        match (quote, character) {
            (None, '\'' | '"') => {
                quote = Some(character);
                started = true;
            }
            (Some(open), close) if open == close => quote = None,
            (Some('"'), '\\') => match chars.next() {
                Some(next) => current.push(next),
                None => current.push('\\'),
            },
            (None, space) if space.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            (_, other) => {
                current.push(other);
                started = true;
            }
        }
    }
    if started {
        words.push(current);
    }
    words
}

#[cfg(test)]
#[cfg(unix)]
mod program_tests {
    //! The programs of `gpg.x509.program`, `gpg.ssh.program` and
    //! `gpg.ssh.defaultKeyCommand` are scripts that write what the real
    //! programs write, so that the arguments and the handling of the output are
    //! checked without GnuPG or OpenSSH.

    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use nurt_contracts::stage::CancelToken;

    use super::super::error::{NO_KEY, UNSUPPORTED_FORMAT, is_problem};
    use super::*;
    use crate::send_pack::testing::ScriptHost;

    fn script(dir: &Path, name: &str, body: &str) -> String {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
        path.to_string_lossy().into_owned()
    }

    const GPGSM_OK: &str = r"cat >/dev/null
echo '[GNUPG:] SIG_CREATED D 22 8 00 1700000000 abcdef0123' >&2
printf -- '-----BEGIN SIGNED MESSAGE-----\nMIIB\n-----END SIGNED MESSAGE-----\n'";

    const SSH_KEYGEN_OK: &str = r#"for last; do :; done
printf -- '-----BEGIN SSH SIGNATURE-----\nAAAA\n-----END SSH SIGNATURE-----\n' > "$last.sig""#;

    #[test]
    fn x509_runs_the_program_with_the_arguments_of_git() {
        let dir = tempfile::tempdir().expect("tempdir");
        let program = script(dir.path(), "gpgsm", GPGSM_OK);
        let host = ScriptHost::default();
        let cancel = CancelToken::new();
        let runner = Some(Runner {
            host: &host,
            cancel: &cancel,
        });
        let mut config = SigningConfig::new(SignatureFormat::X509, 1);
        config.x509_program = Some(program.clone());
        config.signing_key = Some("me@example.test".to_owned());
        let signature = sign_x509(runner, b"payload", &config).expect("signed");
        assert_eq!(signature.format, SignatureFormat::X509);
        assert_eq!(signature.key, "ABCDEF0123");
        assert!(signature.armored.starts_with(X509_ARMOR_HEADER));
        let calls = host.calls.lock().expect("calls");
        assert_eq!(calls[0].0, program);
        assert_eq!(calls[0].1, ["--status-fd=2", "-bsau", "me@example.test"]);
    }

    #[test]
    fn x509_without_a_program_service_or_a_key_is_an_error_of_signing() {
        let config = SigningConfig::new(SignatureFormat::X509, 1);
        let error = sign_x509(None, b"payload", &config).expect_err("no host");
        assert!(is_problem(&error, UNSUPPORTED_FORMAT));
        let dir = tempfile::tempdir().expect("tempdir");
        let program = script(
            dir.path(),
            "gpgsm",
            "cat >/dev/null\necho '[GNUPG:] INV_SGNR 9 nobody' >&2\nexit 2",
        );
        let host = ScriptHost::default();
        let cancel = CancelToken::new();
        let mut config = SigningConfig::new(SignatureFormat::X509, 1);
        config.x509_program = Some(program);
        config.signing_key = Some("nobody".to_owned());
        let error = sign_x509(
            Some(Runner {
                host: &host,
                cancel: &cancel,
            }),
            b"payload",
            &config,
        )
        .expect_err("no key");
        assert!(is_problem(&error, NO_KEY));
    }

    #[test]
    fn ssh_runs_the_program_as_git_does_for_a_key_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let program = script(dir.path(), "ssh-keygen", SSH_KEYGEN_OK);
        let host = ScriptHost::default();
        let cancel = CancelToken::new();
        let mut config = SigningConfig::new(SignatureFormat::Ssh, 1);
        config.ssh_program = Some(program.clone());
        config.signing_key = Some("/keys/id_ed25519".to_owned());
        let signature = sign_ssh(
            Some(Runner {
                host: &host,
                cancel: &cancel,
            }),
            b"payload",
            &config,
        )
        .expect("signed");
        assert_eq!(signature.format, SignatureFormat::Ssh);
        assert!(
            signature
                .armored
                .starts_with(b"-----BEGIN SSH SIGNATURE-----\n")
        );
        let calls = host.calls.lock().expect("calls");
        assert_eq!(calls[0].0, program);
        assert_eq!(
            &calls[0].1[..6],
            ["-Y", "sign", "-n", "git", "-f", "/keys/id_ed25519"]
        );
        assert_eq!(calls[0].1.len(), 7);
    }

    #[test]
    fn ssh_starts_a_relative_program_in_the_work_tree_as_git_does() {
        let work = tempfile::tempdir().expect("tempdir");
        script(work.path(), "ssh-keygen-wrapper", SSH_KEYGEN_OK);
        let host = ScriptHost::default();
        let cancel = CancelToken::new();
        let mut config = SigningConfig::new(SignatureFormat::Ssh, 1).in_work_dir(work.path());
        config.ssh_program = Some("./ssh-keygen-wrapper".to_owned());
        config.signing_key = Some("/keys/id_ed25519".to_owned());
        let signature = sign_ssh(
            Some(Runner {
                host: &host,
                cancel: &cancel,
            }),
            b"payload",
            &config,
        )
        .expect("signed");
        assert_eq!(signature.format, SignatureFormat::Ssh);
        let calls = host.calls.lock().expect("calls");
        assert_eq!(calls[0].0, "./ssh-keygen-wrapper");
    }

    #[test]
    fn the_default_key_command_names_a_literal_key_that_goes_to_the_agent() {
        let dir = tempfile::tempdir().expect("tempdir");
        let program = script(dir.path(), "ssh-keygen", SSH_KEYGEN_OK);
        let lister = script(
            dir.path(),
            "ssh-add",
            "echo 'The agent has 1 identity'\necho 'ssh-ed25519 AAAAC3Nza me@example.test'",
        );
        let host = ScriptHost::default();
        let cancel = CancelToken::new();
        let mut config = SigningConfig::new(SignatureFormat::Ssh, 1);
        config.ssh_program = Some(program);
        config.ssh_default_key_command = Some(format!("{lister} -L"));
        let error = sign_ssh(
            Some(Runner {
                host: &host,
                cancel: &cancel,
            }),
            b"payload",
            &config,
        )
        .expect_err("the first line is not a key");
        assert!(is_problem(&error, NO_KEY), "{error}");
        let lister = script(
            dir.path(),
            "ssh-add2",
            "echo 'ssh-ed25519 AAAAC3Nza me@example.test'",
        );
        config.ssh_default_key_command = Some(format!("{lister} -L"));
        sign_ssh(
            Some(Runner {
                host: &host,
                cancel: &cancel,
            }),
            b"payload",
            &config,
        )
        .expect("signed");
        let calls = host.calls.lock().expect("calls");
        let signing = calls.last().expect("call");
        assert!(signing.1.contains(&"-U".to_owned()), "{:?}", signing.1);
    }

    #[test]
    fn without_a_program_the_ssh_signature_is_made_in_process() {
        let config = SigningConfig::new(SignatureFormat::Ssh, 1);
        let error = sign_ssh(None, b"payload", &config).expect_err("no key");
        assert!(is_problem(&error, NO_KEY));
    }
}

#[cfg(test)]
mod tests {
    use super::split_words;

    #[test]
    fn a_command_is_split_into_words_with_quotes() {
        assert_eq!(split_words("ssh-add -L"), ["ssh-add", "-L"]);
        assert_eq!(
            split_words("sh -c 'ssh-add -L | head -n1'"),
            ["sh", "-c", "ssh-add -L | head -n1"]
        );
        assert_eq!(split_words("  a   \"b c\" \"\" d "), ["a", "b c", "", "d"]);
        assert_eq!(split_words("\"a\\\"b\""), ["a\"b"]);
        assert!(split_words("   ").is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
