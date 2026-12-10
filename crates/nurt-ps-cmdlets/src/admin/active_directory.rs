// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-cmdlets::admin::active_directory
// Responsibility:   The cmdlets of the ActiveDirectory module on the directory.* commands.
// Dependencies:     nurt_ps_runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The cmdlets of the `ActiveDirectory` module on the commands
//! `directory.find`, `directory.create`, `directory.modify`,
//! `directory.remove`, `directory.member`, `directory.password` and
//! `directory.account` of the LDAP client of Nurt (package P9).
//!
//! `-Filter` is translated to an LDAP filter by [`super::ad_filter`] and
//! passed as `filter`; `-LDAPFilter` is passed as it is. `-Server` becomes
//! `server`, `-Credential` becomes `bind_user` and `bind_password`,
//! `-SearchBase` becomes `context` and `-SearchScope` becomes
//! `search_scope`. `Get-ADDomain` and `Get-ADForest` read through
//! `directory.domain` and `directory.forest`, which the engine does not have
//! yet.

use nurt_ps_runtime::cmdlet::ConfirmImpact;
use nurt_ps_runtime::gateway::nurt_string;
use nurt_ps_runtime::{CmdletContext, CommandRegistry, Platform, PsObject, RuntimeError, Value};

use super::ad_filter::{ldap_attribute, translate_filter};
use super::support::{
    Def, Prog, add_all, change, elements, emit, execute, flag, invalid_parameters, json_to_value,
    list, literal_of, p, property, raw, records, sw, text, value_text,
};

type Attributes = serde_json::Map<String, serde_json::Value>;

#[derive(Clone, Copy)]
enum Conv {
    Text,
    Enabled,
    Class,
    Category,
    Scope,
    Raw,
}

struct AdField {
    name: &'static str,
    attributes: &'static [&'static str],
    conv: Conv,
}

/// Builds the description of a directory field from the name, the attributes and the conversion.
const fn af(name: &'static str, attributes: &'static [&'static str], conv: Conv) -> AdField {
    AdField {
        name,
        attributes,
        conv,
    }
}

const USER_FIELDS: &[AdField] = &[
    af(
        "DistinguishedName",
        &["distinguishedName", "dn"],
        Conv::Text,
    ),
    af("Enabled", &["enabled", "userAccountControl"], Conv::Enabled),
    af("GivenName", &["givenName"], Conv::Text),
    af("Name", &["name", "cn"], Conv::Text),
    af("ObjectClass", &["objectClass"], Conv::Class),
    af("ObjectGUID", &["objectGUID"], Conv::Text),
    af("SamAccountName", &["sAMAccountName"], Conv::Text),
    af("SID", &["objectSid"], Conv::Text),
    af("Surname", &["sn"], Conv::Text),
    af("UserPrincipalName", &["userPrincipalName"], Conv::Text),
];

const GROUP_FIELDS: &[AdField] = &[
    af(
        "DistinguishedName",
        &["distinguishedName", "dn"],
        Conv::Text,
    ),
    af("GroupCategory", &["groupType"], Conv::Category),
    af("GroupScope", &["groupType"], Conv::Scope),
    af("Name", &["name", "cn"], Conv::Text),
    af("ObjectClass", &["objectClass"], Conv::Class),
    af("ObjectGUID", &["objectGUID"], Conv::Text),
    af("SamAccountName", &["sAMAccountName"], Conv::Text),
    af("SID", &["objectSid"], Conv::Text),
];

const COMPUTER_FIELDS: &[AdField] = &[
    af(
        "DistinguishedName",
        &["distinguishedName", "dn"],
        Conv::Text,
    ),
    af("DNSHostName", &["dNSHostName"], Conv::Text),
    af("Enabled", &["enabled", "userAccountControl"], Conv::Enabled),
    af("Name", &["name", "cn"], Conv::Text),
    af("ObjectClass", &["objectClass"], Conv::Class),
    af("ObjectGUID", &["objectGUID"], Conv::Text),
    af("SamAccountName", &["sAMAccountName"], Conv::Text),
    af("SID", &["objectSid"], Conv::Text),
    af("UserPrincipalName", &["userPrincipalName"], Conv::Text),
];

const UNIT_FIELDS: &[AdField] = &[
    af(
        "DistinguishedName",
        &["distinguishedName", "dn"],
        Conv::Text,
    ),
    af("Name", &["name", "ou"], Conv::Text),
    af("ObjectClass", &["objectClass"], Conv::Class),
    af("ObjectGUID", &["objectGUID"], Conv::Text),
];

const PRINCIPAL_FIELDS: &[AdField] = &[
    af(
        "DistinguishedName",
        &["distinguishedName", "dn"],
        Conv::Text,
    ),
    af("Name", &["name", "cn"], Conv::Text),
    af("ObjectClass", &["objectClass"], Conv::Class),
    af("ObjectGUID", &["objectGUID"], Conv::Text),
    af("SamAccountName", &["sAMAccountName"], Conv::Text),
    af("SID", &["objectSid"], Conv::Text),
];

const DOMAIN_FIELDS: &[AdField] = &[
    af(
        "DistinguishedName",
        &["distinguishedName", "dn"],
        Conv::Text,
    ),
    af("DNSRoot", &["dnsRoot", "dns_root"], Conv::Text),
    af("Forest", &["forest"], Conv::Text),
    af("Name", &["name"], Conv::Text),
    af("NetBIOSName", &["netBIOSName", "netbios_name"], Conv::Text),
    af("DomainMode", &["domainMode", "domain_mode"], Conv::Text),
    af("PDCEmulator", &["pdcEmulator", "pdc_emulator"], Conv::Text),
    af(
        "InfrastructureMaster",
        &["infrastructureMaster"],
        Conv::Text,
    ),
    af("RIDMaster", &["ridMaster"], Conv::Text),
    af("ObjectGUID", &["objectGUID"], Conv::Text),
];

const FOREST_FIELDS: &[AdField] = &[
    af("Name", &["name"], Conv::Text),
    af("RootDomain", &["rootDomain", "root_domain"], Conv::Text),
    af("ForestMode", &["forestMode", "forest_mode"], Conv::Text),
    af("SchemaMaster", &["schemaMaster"], Conv::Text),
    af("DomainNamingMaster", &["domainNamingMaster"], Conv::Text),
    af("Domains", &["domains"], Conv::Raw),
    af("GlobalCatalogs", &["globalCatalogs"], Conv::Raw),
];

const USER_ATTRIBUTES: &[&str] = &[
    "distinguishedName",
    "userAccountControl",
    "givenName",
    "name",
    "objectClass",
    "objectGUID",
    "sAMAccountName",
    "objectSid",
    "sn",
    "userPrincipalName",
];

const GROUP_ATTRIBUTES: &[&str] = &[
    "distinguishedName",
    "groupType",
    "name",
    "objectClass",
    "objectGUID",
    "sAMAccountName",
    "objectSid",
];

const COMPUTER_ATTRIBUTES: &[&str] = &[
    "distinguishedName",
    "dNSHostName",
    "userAccountControl",
    "name",
    "objectClass",
    "objectGUID",
    "sAMAccountName",
    "objectSid",
    "userPrincipalName",
];

const UNIT_ATTRIBUTES: &[&str] = &["distinguishedName", "name", "objectClass", "objectGUID"];

/// The kinds of objects of the cmdlets.
#[derive(Clone, Copy)]
enum Kind {
    User,
    Group,
    Computer,
    Unit,
}

impl Kind {
    /// Returns the lower case word of the kind of object.
    fn word(self) -> &'static str {
        match self {
            Kind::User => "user",
            Kind::Group => "group",
            Kind::Computer => "computer",
            Kind::Unit => "unit",
        }
    }

    /// Returns the fields of the kind of object.
    fn fields(self) -> &'static [AdField] {
        match self {
            Kind::User => USER_FIELDS,
            Kind::Group => GROUP_FIELDS,
            Kind::Computer => COMPUTER_FIELDS,
            Kind::Unit => UNIT_FIELDS,
        }
    }

    /// Returns the directory attributes that are requested for the kind of object.
    fn attributes(self) -> &'static [&'static str] {
        match self {
            Kind::User => USER_ATTRIBUTES,
            Kind::Group => GROUP_ATTRIBUTES,
            Kind::Computer => COMPUTER_ATTRIBUTES,
            Kind::Unit => UNIT_ATTRIBUTES,
        }
    }

    /// Returns the type names of the kind of object.
    fn type_names(self) -> &'static [&'static str] {
        match self {
            Kind::User => &[
                "Microsoft.ActiveDirectory.Management.ADUser",
                "Microsoft.ActiveDirectory.Management.ADAccount",
                "Microsoft.ActiveDirectory.Management.ADPrincipal",
                "Microsoft.ActiveDirectory.Management.ADObject",
            ],
            Kind::Group => &[
                "Microsoft.ActiveDirectory.Management.ADGroup",
                "Microsoft.ActiveDirectory.Management.ADPrincipal",
                "Microsoft.ActiveDirectory.Management.ADObject",
            ],
            Kind::Computer => &[
                "Microsoft.ActiveDirectory.Management.ADComputer",
                "Microsoft.ActiveDirectory.Management.ADAccount",
                "Microsoft.ActiveDirectory.Management.ADPrincipal",
                "Microsoft.ActiveDirectory.Management.ADObject",
            ],
            Kind::Unit => &[
                "Microsoft.ActiveDirectory.Management.ADOrganizationalUnit",
                "Microsoft.ActiveDirectory.Management.ADObject",
            ],
        }
    }
}

/// Registers the cmdlets of the module.
pub(crate) fn register(registry: &mut CommandRegistry, platform: Platform) {
    const MODULE: &str = "ActiveDirectory";
    let connection = || {
        vec![
            p("Server", "string"),
            p("Credential", "object"),
            p("AuthType", "string").one_of(&["Negotiate", "Basic"]),
        ]
    };
    let getter = |extra: Vec<nurt_ps_runtime::ParameterSpec>| {
        let mut parameters = vec![
            p("Identity", "object").position(0).from_pipeline(),
            p("Filter", "string"),
            p("LDAPFilter", "string"),
            p("SearchBase", "string"),
            p("SearchScope", "string").one_of(&["Base", "OneLevel", "Subtree"]),
            p("Properties", "string[]").position(1),
            p("ResultSetSize", "int"),
        ];
        parameters.extend(extra);
        parameters.extend(connection());
        parameters
    };
    let mut user_values = vec![
        p("Name", "string").position(0),
        p("SamAccountName", "string"),
        p("GivenName", "string"),
        p("Surname", "string"),
        p("DisplayName", "string"),
        p("UserPrincipalName", "string"),
        p("Description", "string"),
        p("EmailAddress", "string"),
        p("Department", "string"),
        p("Title", "string"),
        p("Company", "string"),
        p("Office", "string"),
        p("OfficePhone", "string"),
        p("MobilePhone", "string"),
        p("City", "string"),
        p("Manager", "object"),
        p("Path", "string"),
        p("AccountPassword", "object"),
        p("Enabled", "bool"),
        p("OtherAttributes", "hashtable"),
        sw("PassThru"),
    ];
    user_values.extend(connection());
    let mut set_user = vec![
        p("Identity", "object")
            .position(0)
            .mandatory()
            .from_pipeline(),
        p("GivenName", "string"),
        p("Surname", "string"),
        p("DisplayName", "string"),
        p("UserPrincipalName", "string"),
        p("SamAccountName", "string"),
        p("Description", "string"),
        p("EmailAddress", "string"),
        p("Department", "string"),
        p("Title", "string"),
        p("Company", "string"),
        p("Office", "string"),
        p("OfficePhone", "string"),
        p("MobilePhone", "string"),
        p("City", "string"),
        p("Manager", "object"),
        p("Enabled", "bool"),
        p("Replace", "hashtable"),
        p("Add", "hashtable"),
        p("Remove", "hashtable"),
        p("Clear", "string[]"),
        sw("PassThru"),
    ];
    set_user.extend(connection());
    let mut identity_only = vec![
        p("Identity", "object")
            .position(0)
            .mandatory()
            .from_pipeline(),
    ];
    identity_only.extend(connection());
    let mut remove_params = identity_only.clone();
    remove_params.push(sw("Recursive"));
    let mut member_params = vec![
        p("Identity", "object")
            .position(0)
            .mandatory()
            .from_pipeline(),
        p("Members", "object[]").position(1).mandatory(),
    ];
    member_params.extend(connection());
    let mut group_member = vec![
        p("Identity", "object")
            .position(0)
            .mandatory()
            .from_pipeline(),
        sw("Recursive"),
    ];
    group_member.extend(connection());
    let mut password_params = vec![
        p("Identity", "object")
            .position(0)
            .mandatory()
            .from_pipeline(),
        p("NewPassword", "object").position(1),
        p("OldPassword", "object"),
        sw("Reset"),
    ];
    password_params.extend(connection());
    let mut search_params = vec![
        sw("AccountDisabled"),
        sw("LockedOut"),
        sw("PasswordExpired"),
        sw("AccountExpired"),
        sw("AccountInactive"),
        sw("PasswordNeverExpires"),
        sw("UsersOnly"),
        sw("ComputersOnly"),
        p("SearchBase", "string"),
        p("TimeSpan", "timespan"),
    ];
    search_params.extend(connection());
    let mut domain_params = vec![p("Identity", "object").position(0).from_pipeline()];
    domain_params.extend(connection());
    let defs = vec![
        Def::new(
            "Get-ADUser",
            MODULE,
            "Gets one or more Active Directory users.",
            get_ad_user,
        )
        .params(getter(Vec::new())),
        Def::new(
            "Get-ADGroup",
            MODULE,
            "Gets one or more Active Directory groups.",
            get_ad_group,
        )
        .params(getter(Vec::new())),
        Def::new(
            "Get-ADComputer",
            MODULE,
            "Gets one or more Active Directory computers.",
            get_ad_computer,
        )
        .params(getter(Vec::new())),
        Def::new(
            "Get-ADOrganizationalUnit",
            MODULE,
            "Gets one or more Active Directory organizational units.",
            get_ad_organizational_unit,
        )
        .params(getter(Vec::new())),
        Def::new(
            "Get-ADGroupMember",
            MODULE,
            "Gets the members of an Active Directory group.",
            get_ad_group_member,
        )
        .params(group_member),
        Def::new(
            "New-ADUser",
            MODULE,
            "Creates a new Active Directory user.",
            new_ad_user,
        )
        .params(user_values)
        .changes(ConfirmImpact::Low),
        Def::new(
            "Set-ADUser",
            MODULE,
            "Modifies an Active Directory user.",
            set_ad_user,
        )
        .params(set_user)
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Remove-ADUser",
            MODULE,
            "Removes an Active Directory user.",
            remove_ad_user,
        )
        .params(remove_params)
        .changes(ConfirmImpact::High),
        Def::new(
            "Add-ADGroupMember",
            MODULE,
            "Adds one or more members to an Active Directory group.",
            add_ad_group_member,
        )
        .params(member_params.clone())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Remove-ADGroupMember",
            MODULE,
            "Removes one or more members from an Active Directory group.",
            remove_ad_group_member,
        )
        .params(member_params)
        .changes(ConfirmImpact::High),
        Def::new(
            "Set-ADAccountPassword",
            MODULE,
            "Modifies or resets the password of an Active Directory account.",
            set_ad_account_password,
        )
        .params(password_params)
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Unlock-ADAccount",
            MODULE,
            "Unlocks an Active Directory account.",
            unlock_ad_account,
        )
        .params(identity_only.clone())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Enable-ADAccount",
            MODULE,
            "Enables an Active Directory account.",
            enable_ad_account,
        )
        .params(identity_only.clone())
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Disable-ADAccount",
            MODULE,
            "Disables an Active Directory account.",
            disable_ad_account,
        )
        .params(identity_only)
        .changes(ConfirmImpact::Medium),
        Def::new(
            "Search-ADAccount",
            MODULE,
            "Gets Active Directory user, computer, or service accounts.",
            search_ad_account,
        )
        .params(search_params),
        Def::new(
            "Get-ADDomain",
            MODULE,
            "Gets an Active Directory domain.",
            get_ad_domain,
        )
        .params(domain_params.clone()),
        Def::new(
            "Get-ADForest",
            MODULE,
            "Gets an Active Directory forest.",
            get_ad_forest,
        )
        .params(domain_params),
    ];
    add_all(registry, platform, defs);
}

/// Case-insensitive lookup of an attribute among `names`.
fn attribute<'a>(map: &'a Attributes, names: &[&str]) -> Option<&'a serde_json::Value> {
    for name in names {
        for (key, value) in map {
            if key.eq_ignore_ascii_case(name) && !value.is_null() {
                return Some(value);
            }
        }
    }
    None
}

/// The attributes of a record: its `properties` map, or the record.
fn attributes_of(record: &serde_json::Value) -> Option<&Attributes> {
    record
        .get("properties")
        .and_then(serde_json::Value::as_object)
        .or_else(|| record.as_object())
}

/// Returns the first text of the value.
fn first_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Array(items) => items
            .first()
            .map(super::support::json_text)
            .unwrap_or_default(),
        other => super::support::json_text(other),
    }
}

/// Converts the attribute of the field to a value.
fn convert(map: &Attributes, field: &AdField) -> Value {
    let Some(found) = attribute(map, field.attributes) else {
        return Value::Null;
    };
    match field.conv {
        Conv::Text => Value::from(first_text(found)),
        Conv::Raw => json_to_value(found),
        Conv::Class => match found {
            serde_json::Value::Array(items) => items.last().map_or(Value::Null, |item| {
                Value::from(super::support::json_text(item))
            }),
            other => Value::from(super::support::json_text(other)),
        },
        Conv::Enabled => match found {
            serde_json::Value::Bool(flag) => Value::Bool(*flag),
            other => {
                let number = match other {
                    serde_json::Value::Number(number) => number.as_i64(),
                    serde_json::Value::String(text) => text.trim().parse::<i64>().ok(),
                    _ => None,
                };
                number.map_or(Value::Null, |uac| Value::Bool(uac & 2 == 0))
            }
        },
        Conv::Category | Conv::Scope => {
            let number = match found {
                serde_json::Value::Number(number) => number.as_i64(),
                serde_json::Value::String(text) => text.trim().parse::<i64>().ok(),
                _ => None,
            };
            let Some(group_type) = number else {
                return Value::from(first_text(found));
            };
            if matches!(field.conv, Conv::Category) {
                Value::from(if group_type & 0x8000_0000 != 0 {
                    "Security"
                } else {
                    "Distribution"
                })
            } else if group_type & 2 != 0 {
                Value::from("Global")
            } else if group_type & 4 != 0 {
                Value::from("DomainLocal")
            } else {
                Value::from("Universal")
            }
        }
    }
}

/// An object of the module built from the attributes of a record: the
/// default properties of `kind`, the requested `extra` properties and, with
/// `all`, every attribute.
fn ad_object(
    map: &Attributes,
    fields: &[AdField],
    type_names: &[&str],
    extra: &[String],
    all: bool,
) -> Value {
    let object = PsObject::custom();
    for field in fields {
        object.set_member(nurt_ps_runtime::PsMember::NoteProperty {
            name: field.name.to_owned(),
            value: convert(map, field),
        });
    }
    if all {
        for (name, value) in map {
            if fields
                .iter()
                .any(|field| field.name.eq_ignore_ascii_case(name))
            {
                continue;
            }
            object.set_member(nurt_ps_runtime::PsMember::NoteProperty {
                name: name.clone(),
                value: json_to_value(value),
            });
        }
    }
    for name in extra {
        if name == "*"
            || fields
                .iter()
                .any(|field| field.name.eq_ignore_ascii_case(name))
        {
            continue;
        }
        let ldap = ldap_attribute(name);
        let value =
            attribute(map, &[ldap.as_str(), name.as_str()]).map_or(Value::Null, json_to_value);
        object.set_member(nurt_ps_runtime::PsMember::NoteProperty {
            name: name.clone(),
            value,
        });
    }
    for name in type_names.iter().rev() {
        object.insert_type_name(name);
    }
    Value::Object(std::sync::Arc::new(object))
}

/// The text that identifies an object given by `-Identity` or `-Members`:
/// the distinguished name of an object, or the text of the value.
fn identity_of(cx: &mut dyn CmdletContext, value: &Value) -> String {
    for name in ["DistinguishedName", "ObjectGUID", "SamAccountName", "Name"] {
        if let Some(found) = property(value, name)
            && !found.is_null()
        {
            return value_text(cx, &found);
        }
    }
    value_text(cx, value)
}

/// `bind_user` and `bind_password` of a credential object.
fn credential_parts(cx: &mut dyn CmdletContext, value: &Value) -> (Option<String>, Option<String>) {
    match value {
        Value::Instance(instance) => {
            let user = instance
                .get_property("UserName", cx)
                .ok()
                .flatten()
                .map(|found| value_text(cx, &found));
            let network = instance
                .invoke_method("GetNetworkCredential", &[], cx)
                .ok()
                .flatten();
            let password = match network {
                Some(Value::Instance(inner)) => inner.get_property("Password", cx).ok().flatten(),
                Some(other) => property(&other, "Password"),
                None => None,
            }
            .map(|found| value_text(cx, &found));
            (user, password)
        }
        other => (
            property(other, "UserName").map(|found| value_text(cx, &found)),
            property(other, "Password").map(|found| value_text(cx, &found)),
        ),
    }
}

/// Appends the connection parameters of the cmdlet to a program.
fn with_connection(cx: &mut dyn CmdletContext, mut program: Prog) -> Prog {
    if let Some(server) = text(cx, "Server") {
        program = program.str("server", &server);
    }
    if let Some(credential) = raw(cx, "Credential") {
        let (user, password) = credential_parts(cx, &credential);
        program = program
            .opt("bind_user", user.as_deref())
            .opt("bind_password", password.as_deref());
    }
    program
}

/// Builds the error for the invalid filter.
fn filter_error(filter: &str, message: &str) -> RuntimeError {
    RuntimeError::new(
        "System.ArgumentException",
        format!("Error parsing query: '{filter}' Error Message: '{message}'"),
    )
    .with_id("ActiveDirectoryCmdlet:System.ArgumentException")
    .with_category(nurt_ps_runtime::ErrorCategory::InvalidArgument)
}

/// The LDAP filter of `-Filter` or `-LDAPFilter`.
fn ldap_filter_of(cx: &mut dyn CmdletContext) -> Result<Option<String>, RuntimeError> {
    if let Some(ldap) = text(cx, "LDAPFilter") {
        return Ok(Some(ldap));
    }
    let Some(filter) = text(cx, "Filter") else {
        return Ok(None);
    };
    let resolver = |name: &str| nurt_ps_runtime::CallContext::get_variable(&*cx, name);
    match translate_filter(&filter, &resolver) {
        Ok(ldap) => Ok(Some(ldap)),
        Err(error) => Err(filter_error(&filter, &error.to_string())),
    }
}

/// Builds the search program for the kind of object.
fn search_program(
    cx: &mut dyn CmdletContext,
    kind: Kind,
) -> Result<(Prog, Vec<String>, bool), RuntimeError> {
    let identity = raw(cx, "Identity");
    let ldap = ldap_filter_of(cx)?;
    if identity.is_none() && ldap.is_none() {
        return Err(invalid_parameters(
            "Parameter set cannot be resolved: -Identity, -Filter or -LDAPFilter is required.",
        ));
    }
    let requested = list(cx, "Properties");
    let all = requested.iter().any(|name| name == "*");
    let mut attributes: Vec<String> = kind
        .attributes()
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    if all {
        attributes = vec!["*".to_owned()];
    } else {
        for name in &requested {
            let ldap_name = ldap_attribute(name);
            if !attributes
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&ldap_name))
            {
                attributes.push(ldap_name);
            }
        }
    }
    let mut program = Prog::new("directory.find");
    if let Some(identity) = &identity {
        let name = identity_of(cx, identity);
        program = program.str("name", &name);
    }
    program = program.word("kind", kind.word());
    program = program.opt("filter", ldap.as_deref());
    if let Some(scope) = text(cx, "SearchScope") {
        program = program.word("search_scope", &scope.to_ascii_lowercase());
    }
    if let Some(base) = text(cx, "SearchBase") {
        program = program.str("context", &base);
    }
    if !requested.is_empty() {
        program = program.list("properties", &attributes);
    }
    let program = with_connection(cx, program);
    Ok((program, requested, all))
}

/// Searches the directory objects of the kind and writes them to the output.
fn get_objects(cx: &mut dyn CmdletContext, kind: Kind) -> Result<(), RuntimeError> {
    let (program, requested, all) = search_program(cx, kind)?;
    let result = execute(cx, "directory.find", &program.build(), false)?;
    let limit = super::support::int(cx, "ResultSetSize");
    let mut out = Vec::new();
    for record in records(&result) {
        if limit.is_some_and(|limit| i64::try_from(out.len()).unwrap_or(i64::MAX) >= limit) {
            break;
        }
        let Some(map) = attributes_of(record) else {
            continue;
        };
        out.push(ad_object(
            map,
            kind.fields(),
            kind.type_names(),
            &requested,
            all,
        ));
    }
    emit(cx, out)
}

/// Implements the Get-ADUser cmdlet.
fn get_ad_user(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    get_objects(cx, Kind::User)
}

/// Implements the Get-ADGroup cmdlet.
fn get_ad_group(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    get_objects(cx, Kind::Group)
}

/// Implements the Get-ADComputer cmdlet.
fn get_ad_computer(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    get_objects(cx, Kind::Computer)
}

/// Implements the Get-ADOrganizationalUnit cmdlet.
fn get_ad_organizational_unit(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    get_objects(cx, Kind::Unit)
}

/// Implements the Get-ADGroupMember cmdlet.
fn get_ad_group_member(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let identity =
        raw(cx, "Identity").ok_or_else(|| invalid_parameters("-Identity is required."))?;
    let group = identity_of(cx, &identity);
    let mut program = Prog::new("directory.find")
        .word("kind", "any")
        .str("members_of", &group);
    if flag(cx, "Recursive") {
        program = program.bool("recursive", true);
    }
    let program = with_connection(cx, program);
    let result = execute(cx, "directory.find", &program.build(), false)?;
    let mut out = Vec::new();
    for record in records(&result) {
        if let Some(map) = attributes_of(record) {
            out.push(ad_object(
                map,
                PRINCIPAL_FIELDS,
                &[
                    "Microsoft.ActiveDirectory.Management.ADPrincipal",
                    "Microsoft.ActiveDirectory.Management.ADObject",
                ],
                &[],
                false,
            ));
        }
    }
    emit(cx, out)
}

/// Literal of an attribute value for the maps of `directory.create` and
/// `directory.modify`.
fn attribute_literal(cx: &mut dyn CmdletContext, value: &Value) -> String {
    match value {
        Value::Array(array) => {
            let items = array.to_vec();
            let parts: Vec<String> = items.iter().map(|item| literal_of(cx, item)).collect();
            format!("[{}]", parts.join(", "))
        }
        other => literal_of(cx, other),
    }
}

/// The attributes that the named parameters of the cmdlet set.
fn named_attributes(cx: &mut dyn CmdletContext) -> Vec<(String, String)> {
    const NAMED: &[&str] = &[
        "SamAccountName",
        "GivenName",
        "Surname",
        "DisplayName",
        "UserPrincipalName",
        "Description",
        "EmailAddress",
        "Department",
        "Title",
        "Company",
        "Office",
        "OfficePhone",
        "MobilePhone",
        "City",
    ];
    let mut entries = Vec::new();
    for name in NAMED {
        if let Some(value) = text(cx, name) {
            entries.push((ldap_attribute(name), nurt_string(&value)));
        }
    }
    if let Some(manager) = raw(cx, "Manager") {
        let text_value = identity_of(cx, &manager);
        entries.push(("manager".to_owned(), nurt_string(&text_value)));
    }
    entries
}

/// Returns the entries of the table parameter.
fn table_entries(cx: &mut dyn CmdletContext, name: &str) -> Vec<(String, String)> {
    let Some(Value::Hashtable(table)) = raw(cx, name) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for (key, value) in table.entries() {
        let attribute_name = ldap_attribute(&value_text(cx, &key));
        entries.push((attribute_name, attribute_literal(cx, &value)));
    }
    entries
}

/// Returns the password parameter as text.
fn password_value(cx: &mut dyn CmdletContext, name: &str) -> Result<Option<String>, RuntimeError> {
    let Some(value) = raw(cx, name) else {
        return Ok(None);
    };
    let text_value = value_text(cx, &value);
    if text_value.starts_with("System.Security.SecureString") {
        return Err(invalid_parameters(
            "The password is a SecureString whose text cannot be read; pass the password as a string.",
        ));
    }
    Ok(Some(text_value))
}

/// Implements the New-ADUser cmdlet.
fn new_ad_user(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let name = text(cx, "Name")
        .or_else(|| text(cx, "SamAccountName"))
        .ok_or_else(|| invalid_parameters("-Name is required."))?;
    let mut entries = named_attributes(cx);
    entries.extend(table_entries(cx, "OtherAttributes"));
    let mut program = Prog::new("directory.create")
        .word("kind", "user")
        .str("name", &name)
        .opt("container", text(cx, "Path").as_deref())
        .map("attributes", &entries);
    if let Some(password) = password_value(cx, "AccountPassword")? {
        program = program.str("password", &password);
    }
    if let Some(enabled) = raw(cx, "Enabled") {
        let state = matches!(enabled, Value::Bool(true) | Value::Switch(true));
        program = program.bool("enabled", state);
    }
    let program = with_connection(cx, program).build();
    if change(cx, &name, "New-ADUser", "directory.create", &program)?.is_some()
        && flag(cx, "PassThru")
    {
        let record = serde_json::json!({ "name": name, "enabled": raw(cx, "Enabled").is_some_and(|v| matches!(v, Value::Bool(true) | Value::Switch(true))) });
        if let Some(map) = record.as_object() {
            emit(
                cx,
                vec![ad_object(
                    map,
                    USER_FIELDS,
                    Kind::User.type_names(),
                    &[],
                    false,
                )],
            )?;
        }
    }
    Ok(())
}

/// Implements the Set-ADUser cmdlet.
fn set_ad_user(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let identity_value =
        raw(cx, "Identity").ok_or_else(|| invalid_parameters("-Identity is required."))?;
    let identity = identity_of(cx, &identity_value);
    let mut set_entries = named_attributes(cx);
    set_entries.extend(table_entries(cx, "Replace"));
    for name in list(cx, "Clear") {
        set_entries.push((ldap_attribute(&name), "null".to_owned()));
    }
    let add_entries = table_entries(cx, "Add");
    let remove_entries = table_entries(cx, "Remove");
    let mut statements: Vec<Prog> = Vec::new();
    if !set_entries.is_empty() || !add_entries.is_empty() || !remove_entries.is_empty() {
        let program = Prog::new("directory.modify")
            .pos(&identity)
            .word("kind", "user")
            .map("set", &set_entries)
            .map("add", &add_entries)
            .map("remove", &remove_entries);
        statements.push(with_connection(cx, program));
    }
    if let Some(enabled) = raw(cx, "Enabled") {
        let action = if matches!(enabled, Value::Bool(true) | Value::Switch(true)) {
            "enable"
        } else {
            "disable"
        };
        let program = Prog::new("directory.account")
            .pos(&identity)
            .word("action", action)
            .word("kind", "user");
        statements.push(with_connection(cx, program));
    }
    let mut iterator = statements.into_iter();
    let Some(mut program) = iterator.next() else {
        return Ok(());
    };
    for next in iterator {
        program = program.then(&next);
    }
    change(
        cx,
        &identity,
        "Set-ADUser",
        "directory.modify",
        &program.build(),
    )?;
    Ok(())
}

/// Implements the Remove-ADUser cmdlet.
fn remove_ad_user(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let identity_value =
        raw(cx, "Identity").ok_or_else(|| invalid_parameters("-Identity is required."))?;
    let identity = identity_of(cx, &identity_value);
    let mut program = Prog::new("directory.remove")
        .pos(&identity)
        .word("kind", "user");
    if flag(cx, "Recursive") {
        program = program.bool("recursive", true);
    }
    let program = with_connection(cx, program).build();
    change(cx, &identity, "Remove-ADUser", "directory.remove", &program)?;
    Ok(())
}

/// Adds or removes the members of a group.
fn group_members(
    cx: &mut dyn CmdletContext,
    action: &str,
    cmdlet: &str,
) -> Result<(), RuntimeError> {
    let identity_value =
        raw(cx, "Identity").ok_or_else(|| invalid_parameters("-Identity is required."))?;
    let group = identity_of(cx, &identity_value);
    let members_value =
        raw(cx, "Members").ok_or_else(|| invalid_parameters("-Members is required."))?;
    let mut members = Vec::new();
    for item in elements(&members_value) {
        members.push(identity_of(cx, &item));
    }
    let program = Prog::new("directory.member")
        .str("group", &group)
        .list("members", &members)
        .word("action", action);
    let program = with_connection(cx, program).build();
    change(cx, &group, cmdlet, "directory.member", &program)?;
    Ok(())
}

/// Implements the Add-ADGroupMember cmdlet.
fn add_ad_group_member(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    group_members(cx, "add", "Add-ADGroupMember")
}

/// Implements the Remove-ADGroupMember cmdlet.
fn remove_ad_group_member(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    group_members(cx, "remove", "Remove-ADGroupMember")
}

/// Implements the Set-ADAccountPassword cmdlet.
fn set_ad_account_password(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let identity_value =
        raw(cx, "Identity").ok_or_else(|| invalid_parameters("-Identity is required."))?;
    let identity = identity_of(cx, &identity_value);
    let password = password_value(cx, "NewPassword")?
        .ok_or_else(|| invalid_parameters("-NewPassword is required."))?;
    let program = Prog::new("directory.password")
        .pos(&identity)
        .pos(&password)
        .word("kind", "any");
    let program = with_connection(cx, program).build();
    change(
        cx,
        &identity,
        "Set-ADAccountPassword",
        "directory.password",
        &program,
    )?;
    Ok(())
}

/// Runs an action on an account.
fn account_action(
    cx: &mut dyn CmdletContext,
    action: &str,
    cmdlet: &str,
) -> Result<(), RuntimeError> {
    let identity_value =
        raw(cx, "Identity").ok_or_else(|| invalid_parameters("-Identity is required."))?;
    let identity = identity_of(cx, &identity_value);
    let program = Prog::new("directory.account")
        .pos(&identity)
        .word("action", action)
        .word("kind", "any");
    let program = with_connection(cx, program).build();
    change(cx, &identity, cmdlet, "directory.account", &program)?;
    Ok(())
}

/// Implements the Unlock-ADAccount cmdlet.
fn unlock_ad_account(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    account_action(cx, "unlock", "Unlock-ADAccount")
}

/// Implements the Enable-ADAccount cmdlet.
fn enable_ad_account(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    account_action(cx, "enable", "Enable-ADAccount")
}

/// Implements the Disable-ADAccount cmdlet.
fn disable_ad_account(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    account_action(cx, "disable", "Disable-ADAccount")
}

/// Implements the Search-ADAccount cmdlet.
fn search_ad_account(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    let mut states: Vec<(&str, Option<&str>)> = Vec::new();
    if flag(cx, "AccountDisabled") {
        states.push(("disabled", None));
    }
    if flag(cx, "LockedOut") {
        states.push(("locked", None));
    }
    if flag(cx, "PasswordExpired") {
        states.push(("password_expired", None));
    }
    if flag(cx, "AccountExpired") {
        states.push(("expired", None));
    }
    if flag(cx, "AccountInactive") {
        states.push(("inactive", None));
    }
    if flag(cx, "PasswordNeverExpires") {
        states.push((
            "",
            Some("(userAccountControl:1.2.840.113556.1.4.803:=65536)"),
        ));
    }
    if states.is_empty() {
        return Err(invalid_parameters(
            "Parameter set cannot be resolved: choose one of -AccountDisabled, -LockedOut, -PasswordExpired, -AccountExpired, -AccountInactive and -PasswordNeverExpires.",
        ));
    }
    let kind = if flag(cx, "ComputersOnly") {
        "computer"
    } else {
        "user"
    };
    let days = raw(cx, "TimeSpan")
        .and_then(|value| super::support::duration_seconds(&value))
        .map(|seconds| seconds / 86_400);
    let mut out = Vec::new();
    for (state, filter) in states {
        let mut program = Prog::new("directory.find").word("kind", kind);
        if !state.is_empty() {
            program = program.word("state", state);
        }
        if state == "inactive"
            && let Some(days) = days
        {
            program = program.int("inactive_days", days);
        }
        program = program.opt("filter", filter);
        if let Some(base) = text(cx, "SearchBase") {
            program = program.str("context", &base);
        }
        let program = with_connection(cx, program);
        let result = execute(cx, "directory.find", &program.build(), false)?;
        let fields = if kind == "computer" {
            COMPUTER_FIELDS
        } else {
            USER_FIELDS
        };
        let types = if kind == "computer" {
            Kind::Computer.type_names()
        } else {
            Kind::User.type_names()
        };
        for record in records(&result) {
            if let Some(map) = attributes_of(record) {
                out.push(ad_object(map, fields, types, &[], false));
            }
        }
    }
    emit(cx, out)
}

/// Writes a single record that is built from the fields.
fn single_record(
    cx: &mut dyn CmdletContext,
    command: &str,
    fields: &[AdField],
    type_name: &str,
) -> Result<(), RuntimeError> {
    let mut program = Prog::new(command);
    if let Some(identity) = raw(cx, "Identity") {
        let name = identity_of(cx, &identity);
        program = program.pos(&name);
    }
    let program = with_connection(cx, program);
    let result = execute(cx, command, &program.build(), false)?;
    let mut out = Vec::new();
    for record in records(&result) {
        if let Some(map) = attributes_of(record) {
            out.push(ad_object(map, fields, &[type_name], &[], false));
        }
    }
    emit(cx, out)
}

/// Implements the Get-ADDomain cmdlet.
fn get_ad_domain(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    single_record(
        cx,
        "directory.domain",
        DOMAIN_FIELDS,
        "Microsoft.ActiveDirectory.Management.ADDomain",
    )
}

/// Implements the Get-ADForest cmdlet.
fn get_ad_forest(cx: &mut dyn CmdletContext) -> Result<(), RuntimeError> {
    single_record(
        cx,
        "directory.forest",
        FOREST_FIELDS,
        "Microsoft.ActiveDirectory.Management.ADForest",
    )
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
