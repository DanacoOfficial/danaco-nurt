// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::hyperv::cimxml
// Responsibility:   The text form of embedded instances that Hyper-V takes as method parameters.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The text form of embedded instances that Hyper-V takes as method
//! parameters.
//!
//! The methods of the virtualization provider receive the settings of a
//! machine, a disk or a resource as the text of a CIM instance
//! (`<INSTANCE CLASSNAME="...">`, the format `WMI_OBJ_TEXT_CIM_DTD_2_0` that
//! `IWbemClassObject::GetText` writes). Every value that a command puts into
//! such a text is escaped, so a name cannot end the element that holds it.

/// CIM type of a property of an embedded instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CimType {
    /// `string`.
    Text,
    /// `uint16`.
    Unsigned16,
    /// `uint32`.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    Unsigned32,
    /// `uint64`.
    Unsigned64,
    /// `boolean`.
    #[allow(
        dead_code,
        reason = "kept for the platform backends and the next stages of this module"
    )]
    Boolean,
}

impl CimType {
    /// The name of the type in the text of an instance.
    #[must_use]
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Text => "string",
            Self::Unsigned16 => "uint16",
            Self::Unsigned32 => "uint32",
            Self::Unsigned64 => "uint64",
            Self::Boolean => "boolean",
        }
    }
}

/// A property of an embedded instance: the name, the type and the value as
/// the text that is written between `<VALUE>` and `</VALUE>`.
pub(crate) type Property = (&'static str, CimType, String);

/// A property of type `string`.
pub(crate) fn text(name: &'static str, value: &str) -> Property {
    (name, CimType::Text, value.to_owned())
}

/// A property of type `uint16`.
pub(crate) fn unsigned16(name: &'static str, value: u16) -> Property {
    (name, CimType::Unsigned16, value.to_string())
}

/// A property of type `uint64`.
pub(crate) fn unsigned64(name: &'static str, value: u64) -> Property {
    (name, CimType::Unsigned64, value.to_string())
}

/// A property of type `boolean`.
#[allow(
    dead_code,
    reason = "kept for the platform backends and the next stages of this module"
)]
/// Builds a boolean property.
pub(crate) fn boolean(name: &'static str, value: bool) -> Property {
    (
        name,
        CimType::Boolean,
        if value { "TRUE" } else { "FALSE" }.to_owned(),
    )
}

/// Escapes the characters that XML reserves.
///
/// ```text
/// a&b<c>"d" -> a&amp;b&lt;c&gt;&quot;d&quot;
/// ```
/// The example shows the use of `escape`.
#[must_use]
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// The text of an embedded instance of `class` with the properties.
#[must_use]
pub(crate) fn instance(class: &str, properties: &[Property]) -> String {
    let mut out = format!("<INSTANCE CLASSNAME=\"{}\">", escape(class));
    for (name, kind, value) in properties {
        out.push_str(&format!(
            "<PROPERTY NAME=\"{name}\" TYPE=\"{}\"><VALUE>{}</VALUE></PROPERTY>",
            kind.name(),
            escape(value)
        ));
    }
    out.push_str("</INSTANCE>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: an instance lists typed properties.
    #[test]
    fn an_instance_lists_typed_properties() {
        let text = instance(
            "Msvm_MemorySettingData",
            &[
                text("InstanceID", "Microsoft:1\\2"),
                unsigned64("VirtualQuantity", 2_048),
                boolean("DynamicMemoryEnabled", false),
            ],
        );
        assert_eq!(
            text,
            "<INSTANCE CLASSNAME=\"Msvm_MemorySettingData\">\
             <PROPERTY NAME=\"InstanceID\" TYPE=\"string\"><VALUE>Microsoft:1\\2</VALUE></PROPERTY>\
             <PROPERTY NAME=\"VirtualQuantity\" TYPE=\"uint64\"><VALUE>2048</VALUE></PROPERTY>\
             <PROPERTY NAME=\"DynamicMemoryEnabled\" TYPE=\"boolean\"><VALUE>FALSE</VALUE></PROPERTY>\
             </INSTANCE>"
        );
    }

    /// Covers the case: values cannot close their element.
    #[test]
    fn values_cannot_close_their_element() {
        let text = instance(
            "Msvm_VirtualSystemSettingData",
            &[text("ElementName", "a</VALUE><X/>&\"'")],
        );
        assert!(text.contains("a&lt;/VALUE&gt;&lt;X/&gt;&amp;&quot;&apos;"));
        assert_eq!(text.matches("</VALUE>").count(), 1);
    }

    /// Covers the case: small integers are written in decimal.
    #[test]
    fn small_integers_are_written_in_decimal() {
        assert_eq!(unsigned16("Format", 3).2, "3");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
