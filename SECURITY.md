<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           SECURITY.md -->
<!-- Responsibility:   Documents Security Policy. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Security Policy

Danaco Holding Group Sp. z o.o. maintains Danaco Nurt, publishes its releases and
is responsible for its security.

## Reporting a vulnerability

Suspected vulnerabilities are reported by e-mail to support@danaco-group.pl with
the subject line starting with `[security] nurt`, not in a public issue, pull
request or discussion.

A report contains, as far as available:

- the affected version or release artifact;
- the operating system and architecture;
- a description of the issue and its impact;
- steps to reproduce, a proof of concept or a minimal Nurt program;
- any known mitigations.

Reports may be written in English or Polish.

## Scope

The following are in scope:

- the `nurt` executable and the `libnurt` library of a release;
- the Model Context Protocol server and the language server provided by `nurt`;
- the trash of changes, including recovery and undo;
- release artifacts, installers and packages published by Danaco Holding Group
  Sp. z o.o.

Examples of relevant issues: execution of effects that were not shown or not
permitted by the program check, escapes from the configured working scope,
loss or corruption of trash data, unsafe extraction of archives, command
injection through argument quoting, memory safety defects in the C interface,
and disclosure of credentials or environment data in reports.

The following are out of scope:

- vulnerabilities in third-party programs started by a Nurt program on the
  user's request, which are reported to their maintainers;
- issues that require an attacker to already control the user account or the
  configuration files of the user;
- denial of service through programs that intentionally consume resources
  beyond configured limits.

The copy-on-write layers of `run … sandbox: true` on Linux keep a program from
changing files by accident; they are not a security boundary. In scope are a
change of a real file by a program in a layer without `sandbox.commit`, a
commit of an entry that the call did not choose, and a path of `sandbox.mask`
or a hidden directory that a program in a layer can read. Out of scope are
what the layers do not claim to stop: reads of the files that the account can
read, the network with `sandbox_net: log` or `allow`, a system service reached
through a socket that is not masked, and a bug of the kernel reached from a
user namespace.

Vulnerabilities in third-party Rust crates used by Danaco Nurt are also
reported to the maintainers of the crate and, where applicable, to the RustSec
advisory database.

## Handling process

| Step | Target time |
|---|---|
| Acknowledgement of the report | within 3 business days |
| Initial assessment and severity rating | within 10 business days |
| Fix for a critical vulnerability | within 7 days of confirmation |
| Coordinated public disclosure | within 90 days of the report, or earlier when a fix is released |

The reporter is informed of the progress of the assessment and of the planned
release date. Fixed vulnerabilities are described in a security advisory of the
repository and in [CHANGELOG.md](CHANGELOG.md); a CVE identifier is requested
where appropriate. Reporters are credited in the advisory unless they ask
otherwise.

## Verifying a release

Every release has the file `checksums.txt` with the SHA-256 digests of its
archives and the detached OpenPGP signature `checksums.txt.asc` of that file.
The releases from 0.1.8 are signed with the key

```text
Danaco Nurt (Danaco Holding Group Sp. z o.o.) <support@danaco-group.pl>
F6F1 FF0D A87F DE26 E453  7B50 C54E D0C4 ED9C 0643
```

and the releases 0.1.0 to 0.1.7 with the key
`5BEC C5F4 067A 8392 8961  8DB7 65E3 E606 1204 E0FC` of the same name. The file
`packaging/release/danaco-nurt.asc` holds both public keys. The release is
verified with:

```sh
gpg --import danaco-nurt.asc
gpg --verify checksums.txt.asc checksums.txt
sha256sum --check checksums.txt
```

The tag of every release is signed and is verified with `git tag -v`.

### Verifying the Windows files

The executable `nurt.exe` and the setup files `nurt-<version>-<target>-setup.exe`
of the releases from 0.1.6 carry an Authenticode signature. The signer is
`CN=Danaco Holding Group Sp. z o.o.` (certificate
`packaging/release/danaco-nurt-codesign.pem`, valid to 2029-12-03, extended key
usage Code Signing, address `support@danaco-group.pl`). The certificate is
issued by the certification authority of Danaco Holding Group Sp. z o.o.:

```text
CN=Danaco Holding Group Root CA, O=Danaco Holding Group Sp. z o.o., C=PL
emailAddress=support@danaco-group.pl
valid to 2046-12-03
SHA-256 72:A6:A4:F3:70:53:47:0E:03:37:0D:1C:D7:E5:FA:E2:48:35:9A:65:44:56:82:A7:23:30:82:41:C2:D2:E6:D0
```

The authority is the file `packaging/release/danaco-root-ca.pem`. Windows trusts
it only after it is installed. Compare the SHA-256 value above with the value
that `certutil -hashfile danaco-root-ca.pem SHA256` or
`openssl x509 -in danaco-root-ca.pem -noout -fingerprint -sha256` prints, then
install the authority as administrator:

```bat
copy danaco-root-ca.pem danaco-root-ca.cer
certutil -addstore Root danaco-root-ca.cer
```

Alternatively import the file into "Trusted Root Certification Authorities"
(`certmgr.msc`, or `certlm.msc` for all users). The signature is then verified
with:

```powershell
Get-AuthenticodeSignature .\nurt.exe | Format-List Status, SignerCertificate
```

`Status` is `Valid` and the subject of `SignerCertificate` is
`CN=Danaco Holding Group Sp. z o.o.`. On Linux and macOS:

```sh
osslsigncode verify -CAfile packaging/release/danaco-root-ca.pem -in nurt.exe
```

The command reports `Signature verification: ok`, the signer
`Danaco Holding Group Sp. z o.o.` and the issuer `Danaco Holding Group Root CA`.
The release script stops when a file does not pass this check.

The releases 0.1.1 to 0.1.5 are signed with a self-signed certificate
`CN=Danaco Nurt`, which is the file
`packaging/release/danaco-nurt-codesign-0.1.1-0.1.5.pem`. Verify those releases
with `osslsigncode verify -CAfile packaging/release/danaco-nurt-codesign-0.1.1-0.1.5.pem`;
Windows reports an untrusted root for them until that certificate is imported.

### Verifying the history

Every commit of the `main` branch is signed with a separate OpenPGP key that is
used for commits only. The release key above has certified it.

```text
Danaco Nurt Commit Signing (Danaco Holding Group Sp. z o.o.) <support@danaco-group.pl>
62F8 7C0F 4898 35EF 1C94  EF96 0664 7EE7 17FB BC62
```

The public key is the file `packaging/release/danaco-nurt-commit-signing.asc`.
The history is verified with:

```sh
gpg --import danaco-nurt.asc danaco-nurt-commit-signing.asc
git log --show-signature
git verify-commit <commit>
```

## Supported versions

Version 0.1.0 is the first release. Until the first stable release, security
fixes are applied to the `main` branch and published in a new release. The
support period of stable and long-term support releases will be stated in this
file when they are published.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
