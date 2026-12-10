// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-directory::args
// Responsibility:   The parameters of the directory commands: reading bound arguments into requests.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The parameters of the directory commands: reading bound arguments into
//! requests.
//!
//! The functions here are pure: they read a [`BoundArgs`] and fail with the
//! error of the first parameter that is not valid. The static check of a
//! command and its execution call the same functions, so a malformed program
//! is rejected before it connects.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::stage::BoundArgs;
use nurt_contracts::value::Value;

use crate::access::{AccountAction, AccountRequest, MemberAction, MemberRequest, PasswordRequest};
use crate::change::{CreateRequest, GroupScope, ModifyRequest, RemoveRequest};
use crate::convert::directory_map;
use crate::filter;
use crate::model::{Kind, Scope};
use crate::query::{AccountState, FindRequest, MAX_INACTIVE_DAYS};
use crate::settings::{Auth, Secret, Settings, Tls};

/// Variable that names the server when the call does not.
pub const ENV_SERVER: &str = "NURT_DIRECTORY_SERVER";
/// Variable that holds the name that binds.
pub const ENV_USER: &str = "NURT_DIRECTORY_USER";
/// Variable that holds the password of the bind.
pub const ENV_PASSWORD: &str = "NURT_DIRECTORY_PASSWORD";
/// Variable of Windows that holds the DNS name of the domain of the user.
pub const ENV_WINDOWS_DOMAIN: &str = "USERDNSDOMAIN";

/// A text parameter.
pub(crate) fn text(args: &BoundArgs, name: &str) -> Result<Option<String>> {
    Ok(args.text(name)?.map(str::to_owned))
}

/// A boolean parameter.
fn flag(args: &BoundArgs, name: &str, default: bool) -> Result<bool> {
    Ok(args.bool(name)?.unwrap_or(default))
}

/// A parameter that is a list of texts or one text.
fn texts(args: &BoundArgs, name: &str) -> Result<Option<Vec<String>>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Text(single)) => Ok(Some(vec![single.clone()])),
        Some(Value::List(items)) => items
            .iter()
            .map(|item| match item {
                Value::Text(item) => Ok(item.clone()),
                other => Err(Error::new(
                    ErrorCode::Type,
                    format!(
                        "`{}` expects text items in `{name}`, not {}",
                        args.command(),
                        other.type_name()
                    ),
                )),
            })
            .collect::<Result<Vec<_>>>()
            .map(Some),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`{}` expects list<text> for `{name}`, not {}",
                args.command(),
                other.type_name()
            ),
        )),
    }
}

/// A map parameter of attributes and their values.
fn attributes(args: &BoundArgs, name: &str) -> Result<Vec<(String, Vec<String>)>> {
    match args.value(name) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Map(fields)) => directory_map(fields).ok_or_else(|| {
            Error::new(
                ErrorCode::Type,
                format!(
                    "`{}` expects text, int, bool or a list of them as the values of `{name}`",
                    args.command()
                ),
            )
        }),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`{}` expects map for `{name}`, not {}",
                args.command(),
                other.type_name()
            ),
        )),
    }
}

/// Creates the error of an invalid value with the message.
fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidValue, message)
}

/// A parameter that names a kind; `allowed` lists the kinds that the command
/// accepts.
fn kind(args: &BoundArgs, default: Kind, allowed: &[Kind]) -> Result<Kind> {
    let chosen = match args.text("kind")? {
        Some(word) => Kind::parse(word).ok_or_else(|| {
            invalid(format!("`{word}` is not a kind of directory object")).with_found(word)
        })?,
        None => default,
    };
    if allowed.contains(&chosen) {
        Ok(chosen)
    } else {
        Err(invalid(format!(
            "`{}` does not accept the kind `{}`",
            args.command(),
            chosen.as_str()
        )))
    }
}

/// Returns the required text argument or an error when it is missing.
fn required(args: &BoundArgs, name: &str) -> Result<String> {
    args.require(name)?;
    text(args, name)?.ok_or_else(|| {
        Error::new(
            ErrorCode::MissingParam,
            format!("`{}` needs a value for `{name}`", args.command()),
        )
    })
}

/// The request of `directory.find`.
///
/// # Errors
///
/// `E_TYPE` for a value of the wrong type and `E_INVALID_VALUE` for a filter
/// that is not valid, a word that names no state or scope, or a number of
/// days that leaves the range.
pub fn find_request(args: &BoundArgs) -> Result<FindRequest> {
    let all = [
        Kind::User,
        Kind::Group,
        Kind::Computer,
        Kind::Unit,
        Kind::Any,
    ];
    let mut request = FindRequest::new(kind(args, Kind::Any, &all)?);
    request.name = text(args, "name")?;
    if let Some(extra) = text(args, "filter")? {
        filter::validate(&extra)?;
        request.filter = Some(extra);
    }
    if let Some(word) = args.text("state")? {
        request.state = Some(AccountState::parse(word).ok_or_else(|| {
            invalid(format!("`{word}` is not an account state")).with_found(word)
        })?);
    }
    if let Some(days) = args.int("inactive_days")? {
        request.inactive_days = u32::try_from(days)
            .ok()
            .filter(|days| *days <= MAX_INACTIVE_DAYS)
            .ok_or_else(|| {
                invalid(format!(
                    "`inactive_days` is a number from 0 to {MAX_INACTIVE_DAYS}"
                ))
            })?;
    }
    if let Some(word) = args.text("search_scope")? {
        request.scope = Scope::parse(word)
            .ok_or_else(|| invalid(format!("`{word}` is not a search scope")).with_found(word))?;
    }
    request.base = text(args, "context")?;
    request.properties = texts(args, "properties")?;
    request.members_of = text(args, "members_of")?;
    request.recursive = flag(args, "recursive", false)?;
    Ok(request)
}

/// The request of `directory.create`; `secure` tells whether the connection is
/// encrypted.
///
/// # Errors
///
/// `E_MISSING_PARAM`, `E_TYPE` or `E_INVALID_VALUE` for a parameter that is
/// not valid.
pub fn create_request(args: &BoundArgs, secure: bool) -> Result<CreateRequest> {
    let allowed = [Kind::User, Kind::Group, Kind::Computer, Kind::Unit];
    args.require("kind")?;
    let chosen = kind(args, Kind::User, &allowed)?;
    let mut request = CreateRequest::new(chosen, &required(args, "name")?);
    request.container = text(args, "container")?;
    request.attributes = attributes(args, "attributes")?;
    request.password = text(args, "password")?;
    request.enabled = args.bool("enabled")?;
    if let Some(word) = args.text("group_scope")? {
        request.group_scope = GroupScope::parse(word)
            .ok_or_else(|| invalid(format!("`{word}` is not a group scope")).with_found(word))?;
    }
    request.security = flag(args, "security", true)?;
    request.secure = secure;
    request.base = text(args, "context")?;
    Ok(request)
}

/// The request of `directory.modify`.
///
/// # Errors
///
/// `E_MISSING_PARAM`, `E_TYPE` or `E_INVALID_VALUE` for a parameter that is
/// not valid.
pub fn modify_request(args: &BoundArgs) -> Result<ModifyRequest> {
    let all = [
        Kind::User,
        Kind::Group,
        Kind::Computer,
        Kind::Unit,
        Kind::Any,
    ];
    let mut request = ModifyRequest::new(kind(args, Kind::Any, &all)?, &required(args, "name")?);
    request.set = attributes(args, "set")?;
    request.add = attributes(args, "add")?;
    request.remove = attributes(args, "remove")?;
    request.rename = text(args, "rename")?;
    request.move_to = text(args, "move")?;
    request.base = text(args, "context")?;
    if request.set.is_empty()
        && request.add.is_empty()
        && request.remove.is_empty()
        && request.rename.is_none()
        && request.move_to.is_none()
    {
        return Err(Error::new(
            ErrorCode::MissingParam,
            "`directory.modify` needs at least one of `set`, `add`, `remove`, `rename` and `move`",
        ));
    }
    Ok(request)
}

/// The request of `directory.remove`.
///
/// # Errors
///
/// `E_MISSING_PARAM`, `E_TYPE` or `E_INVALID_VALUE` for a parameter that is
/// not valid.
pub fn remove_request(args: &BoundArgs) -> Result<RemoveRequest> {
    let all = [
        Kind::User,
        Kind::Group,
        Kind::Computer,
        Kind::Unit,
        Kind::Any,
    ];
    Ok(RemoveRequest {
        kind: kind(args, Kind::Any, &all)?,
        name: required(args, "name")?,
        recursive: flag(args, "recursive", false)?,
        base: text(args, "context")?,
    })
}

/// The request of `directory.member`.
///
/// # Errors
///
/// `E_MISSING_PARAM`, `E_TYPE` or `E_INVALID_VALUE` for a parameter that is
/// not valid.
pub fn member_request(args: &BoundArgs) -> Result<MemberRequest> {
    let action = match args.text("action")? {
        Some(word) => MemberAction::parse(word)
            .ok_or_else(|| invalid(format!("`{word}` is not add or remove")).with_found(word))?,
        None => MemberAction::Add,
    };
    args.require("members")?;
    Ok(MemberRequest {
        group: required(args, "group")?,
        members: texts(args, "members")?.unwrap_or_default(),
        action,
        base: text(args, "context")?,
    })
}

/// The request of `directory.password`; `secure` tells whether the connection
/// is encrypted.
///
/// # Errors
///
/// `E_MISSING_PARAM`, `E_TYPE` or `E_INVALID_VALUE` for a parameter that is
/// not valid.
pub fn password_request(args: &BoundArgs, secure: bool) -> Result<PasswordRequest> {
    let accounts = [Kind::User, Kind::Computer, Kind::Any];
    Ok(PasswordRequest {
        kind: kind(args, Kind::User, &accounts)?,
        name: required(args, "name")?,
        password: required(args, "value")?,
        must_change: flag(args, "must_change", false)?,
        unlock: flag(args, "unlock", false)?,
        secure,
        base: text(args, "context")?,
    })
}

/// The request of `directory.account`.
///
/// # Errors
///
/// `E_MISSING_PARAM`, `E_TYPE` or `E_INVALID_VALUE` for a parameter that is
/// not valid.
pub fn account_request(args: &BoundArgs) -> Result<AccountRequest> {
    let accounts = [Kind::User, Kind::Computer, Kind::Any];
    let word = required(args, "action")?;
    let action = AccountAction::parse(&word).ok_or_else(|| {
        invalid(format!("`{word}` is not enable, disable or unlock")).with_found(word)
    })?;
    Ok(AccountRequest {
        kind: kind(args, Kind::User, &accounts)?,
        name: required(args, "name")?,
        action,
        base: text(args, "context")?,
    })
}

/// Checks the parameters that every command shares, without reading the
/// environment or connecting.
///
/// # Errors
///
/// `E_TYPE` or `E_INVALID_VALUE` for a parameter that is not valid.
pub fn check_connection(args: &BoundArgs) -> Result<()> {
    if let Some(word) = args.text("tls")?
        && Tls::parse(word).is_none()
    {
        return Err(invalid(format!("`{word}` is not a transport security")).with_found(word));
    }
    if let Some(word) = args.text("auth")?
        && Auth::parse(word).is_none()
    {
        return Err(invalid(format!("`{word}` is not an authentication")).with_found(word));
    }
    for name in ["server", "bind_user", "bind_password", "context"] {
        args.text(name)?;
    }
    args.bool("verify_tls")?;
    Ok(())
}

/// The connection settings of a call: the parameters, and for what they leave
/// out the environment.
///
/// # Errors
///
/// `E_MISSING_PARAM` when no server is named by the call or the environment,
/// and `E_TYPE` or `E_INVALID_VALUE` for a parameter that is not valid.
pub fn settings(args: &BoundArgs, env: &dyn Fn(&str) -> Option<String>) -> Result<Settings> {
    let server = match text(args, "server")? {
        Some(given) => given,
        None => env(ENV_SERVER)
            .or_else(|| env(ENV_WINDOWS_DOMAIN).map(|domain| domain.to_lowercase()))
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::MissingParam,
                    "no directory server: give `server` or set NURT_DIRECTORY_SERVER",
                )
                .with_help("help directory.find")
            })?,
    };
    let mut settings = Settings::new(server.trim());
    let given_tls = args.is_given("tls");
    if let Some(word) = args.text("tls")? {
        settings.tls = Tls::parse(word).ok_or_else(|| {
            invalid(format!("`{word}` is not a transport security")).with_found(word)
        })?;
    }
    if !given_tls {
        if settings.server.starts_with("ldaps://") {
            settings.tls = Tls::Ldaps;
        } else if settings.server.starts_with("ldap://") {
            settings.tls = Tls::StartTls;
        }
    }
    if let Some(word) = args.text("auth")? {
        settings.auth = Auth::parse(word).ok_or_else(|| {
            invalid(format!("`{word}` is not an authentication")).with_found(word)
        })?;
    }
    settings.bind_user = text(args, "bind_user")?.or_else(|| env(ENV_USER));
    settings.bind_password = text(args, "bind_password")?
        .or_else(|| env(ENV_PASSWORD))
        .map(Secret::new);
    settings.verify = flag(args, "verify_tls", true)?;
    settings.base = text(args, "context")?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nurt_contracts::stage::ArgValue;
    use nurt_contracts::value::Fields;

    /// Builds the arguments of the command from the values for the tests.
    fn args(command: &str, values: &[(&str, Value)]) -> BoundArgs {
        values
            .iter()
            .fold(BoundArgs::new(command), |args, (name, value)| {
                args.with(*name, ArgValue::Value(value.clone()), false)
            })
    }

    /// Creates a text value for the tests.
    fn word(text: &str) -> Value {
        Value::Text(text.to_owned())
    }

    /// Returns no environment variable for the tests.
    fn no_env(_: &str) -> Option<String> {
        None
    }

    /// Covers the case: find reads every parameter.
    #[test]
    fn find_reads_every_parameter() {
        let given = args(
            "directory.find",
            &[
                ("name", word("al*")),
                ("kind", word("user")),
                ("state", word("inactive")),
                ("inactive_days", Value::Int(30)),
                ("search_scope", word("onelevel")),
                ("filter", word("(mail=*)")),
                ("properties", Value::List(vec![word("mail"), word("title")])),
                ("recursive", Value::Bool(true)),
            ],
        );
        let request = find_request(&given).unwrap();
        assert_eq!(request.kind, Kind::User);
        assert_eq!(request.state, Some(AccountState::Inactive));
        assert_eq!(request.inactive_days, 30);
        assert_eq!(request.scope, Scope::OneLevel);
        assert_eq!(request.properties.unwrap(), ["mail", "title"]);
        assert!(request.recursive);
    }

    /// Covers the case: find rejects a bad filter and a bad number.
    #[test]
    fn find_rejects_a_bad_filter_and_a_bad_number() {
        let bad_filter = args("directory.find", &[("filter", word("(mail="))]);
        assert_eq!(
            find_request(&bad_filter).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
        let bad_days = args("directory.find", &[("inactive_days", Value::Int(-1))]);
        assert_eq!(
            find_request(&bad_days).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: create needs a kind and a name and reads attributes.
    #[test]
    fn create_needs_a_kind_and_a_name_and_reads_attributes() {
        let missing = args("directory.create", &[("name", word("alice"))]);
        assert_eq!(
            create_request(&missing, true).unwrap_err().code(),
            ErrorCode::MissingParam
        );
        let mut fields = Fields::new();
        fields.insert("title".to_owned(), word("Engineer"));
        fields.insert("badPwdCount".to_owned(), Value::Int(0));
        let given = args(
            "directory.create",
            &[
                ("kind", word("user")),
                ("name", word("alice")),
                ("attributes", Value::Map(fields)),
                ("password", word("Correct-Horse-9")),
                ("group_scope", word("universal")),
            ],
        );
        let request = create_request(&given, true).unwrap();
        assert_eq!(
            request.attributes[1],
            ("badPwdCount".to_owned(), vec!["0".to_owned()])
        );
        assert_eq!(request.group_scope, GroupScope::Universal);
        assert!(request.secure);
        let any = args(
            "directory.create",
            &[("kind", word("any")), ("name", word("x"))],
        );
        assert_eq!(
            create_request(&any, true).unwrap_err().code(),
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: modify needs something to change.
    #[test]
    fn modify_needs_something_to_change() {
        let nothing = args("directory.modify", &[("name", word("alice"))]);
        assert_eq!(
            modify_request(&nothing).unwrap_err().code(),
            ErrorCode::MissingParam
        );
        let mut set = Fields::new();
        set.insert("title".to_owned(), Value::Null);
        let given = args(
            "directory.modify",
            &[("name", word("alice")), ("set", Value::Map(set))],
        );
        let request = modify_request(&given).unwrap();
        assert_eq!(request.set, [("title".to_owned(), Vec::<String>::new())]);
    }

    /// Covers the case: member defaults to add and takes a single text.
    #[test]
    fn member_defaults_to_add_and_takes_a_single_text() {
        let given = args(
            "directory.member",
            &[("group", word("ops")), ("members", word("alice"))],
        );
        let request = member_request(&given).unwrap();
        assert_eq!(request.action, MemberAction::Add);
        assert_eq!(request.members, ["alice"]);
    }

    /// Covers the case: settings come from the call and then from the environment.
    #[test]
    fn settings_come_from_the_call_and_then_from_the_environment() {
        let given = args("directory.find", &[("verify_tls", Value::Bool(false))]);
        let error = settings(&given, &no_env).unwrap_err();
        assert_eq!(error.code(), ErrorCode::MissingParam);
        let env = |name: &str| match name {
            ENV_SERVER => Some("dc1.corp.example".to_owned()),
            ENV_USER => Some("CN=admin,DC=corp".to_owned()),
            ENV_PASSWORD => Some("pw".to_owned()),
            _ => None,
        };
        let from_env = settings(&given, &env).unwrap();
        assert_eq!(from_env.server, "dc1.corp.example");
        assert_eq!(from_env.bind_user.as_deref(), Some("CN=admin,DC=corp"));
        assert!(!from_env.verify);
        let windows = |name: &str| (name == ENV_WINDOWS_DOMAIN).then(|| "CORP.EXAMPLE".to_owned());
        assert_eq!(settings(&given, &windows).unwrap().server, "corp.example");
    }

    /// Covers the case: a url chooses the transport unless the call does.
    #[test]
    fn a_url_chooses_the_transport_unless_the_call_does() {
        let plain = args("directory.find", &[("server", word("ldap://dc1"))]);
        assert_eq!(settings(&plain, &no_env).unwrap().tls, Tls::StartTls);
        let secure = args("directory.find", &[("server", word("ldaps://dc1"))]);
        assert_eq!(settings(&secure, &no_env).unwrap().tls, Tls::Ldaps);
        let explicit = args(
            "directory.find",
            &[("server", word("ldap://dc1")), ("tls", word("none"))],
        );
        assert_eq!(settings(&explicit, &no_env).unwrap().tls, Tls::None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
