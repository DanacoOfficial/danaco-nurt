// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::package::index::repodata
// Responsibility:   RPM repository metadata of dnf and zypper (`repodata/repomd.xml`).
// Dependencies:     quick_xml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! RPM repository metadata of dnf and zypper (`repodata/repomd.xml`).

use std::io::BufReader;
use std::path::{Path, PathBuf};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use super::{EntrySink, IndexEntry, IndexReport};
use crate::package::compress::open_decoded;
use crate::package::root::{HostEnv, SysPaths};

const DNF_CACHES: [&str; 2] = ["/var/cache/libdnf5", "/var/cache/dnf"];
const ZYPPER_CACHE: &str = "/var/cache/zypp/raw";
const REPOMD: &str = "repomd.xml";
const REPODATA: &str = "repodata";
const PRIMARY_TYPE: &str = "primary";
const SOURCE_ARCHITECTURE: &str = "src";
const MIN_HASH_LENGTH: usize = 8;

/// Reads the index of the DNF packages.
pub(super) fn read_dnf(env: &HostEnv, sink: EntrySink<'_>, report: &mut IndexReport) {
    let repositories = DNF_CACHES
        .iter()
        .flat_map(|cache| env.list_dir(cache))
        .collect();
    read_repositories(repositories, strip_hash, sink, report);
}

/// Reads the index of the Zypper packages.
pub(super) fn read_zypper(env: &HostEnv, sink: EntrySink<'_>, report: &mut IndexReport) {
    let repositories = env.list_dir(ZYPPER_CACHE);
    read_repositories(repositories, str::to_owned, sink, report);
}

/// Reads the packages of the repositories.
fn read_repositories(
    repositories: Vec<PathBuf>,
    source_name: fn(&str) -> String,
    sink: EntrySink<'_>,
    report: &mut IndexReport,
) {
    for repository in repositories {
        let repomd = repository.join(REPODATA).join(REPOMD);
        if !repomd.is_file() {
            continue;
        }
        let name = repository
            .file_name()
            .and_then(|name| name.to_str())
            .map(source_name)
            .unwrap_or_default();
        report.sources_found += 1;
        match read_repository(&repository, &repomd, &name, sink) {
            Ok(()) => report.sources_read += 1,
            Err(detail) => report.warn("corrupt_index", format!("{name}: {detail}")),
        }
    }
}

/// Removes the `-<hash>` suffix that dnf appends to the identifier of a repository.
fn strip_hash(directory: &str) -> String {
    match directory.rsplit_once('-') {
        Some((name, hash))
            if hash.len() >= MIN_HASH_LENGTH && hash.bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            name.to_owned()
        }
        _ => directory.to_owned(),
    }
}

/// Reads the packages of the repository.
fn read_repository(
    repository: &Path,
    repomd: &Path,
    source: &str,
    sink: EntrySink<'_>,
) -> Result<(), String> {
    let primary = primary_location(repomd)?;
    let mut path = repository.join(&primary);
    if !path.is_file() {
        let file = Path::new(&primary)
            .file_name()
            .ok_or("empty primary location")?;
        path = repository.join(REPODATA).join(file);
    }
    let reader = open_decoded(&path).map_err(|error| error.to_string())?;
    read_primary(BufReader::new(reader), source, sink)
}

/// Returns the value of the attribute of the element.
fn attribute(element: &BytesStart<'_>, name: &str) -> Option<String> {
    element
        .attributes()
        .flatten()
        .find(|attribute| attribute.key.as_ref() == name)
        .map(|attribute| attribute.value.to_string())
}

/// Returns the location of the primary data of the repository.
fn primary_location(repomd: &Path) -> Result<String, String> {
    let reader = open_decoded(repomd).map_err(|error| error.to_string())?;
    let mut xml = Reader::from_reader(BufReader::new(reader));
    let mut buffer = Vec::new();
    let mut in_primary = false;
    loop {
        match xml
            .read_event_into(&mut buffer)
            .map_err(|error| error.to_string())?
        {
            Event::Start(element) if element.name().as_ref() == "data" => {
                in_primary = attribute(&element, "type").as_deref() == Some(PRIMARY_TYPE);
            }
            Event::Start(element) | Event::Empty(element)
                if in_primary && element.name().as_ref() == "location" =>
            {
                if let Some(href) = attribute(&element, "href") {
                    return Ok(href);
                }
            }
            Event::End(element) if element.name().as_ref() == "data" => in_primary = false,
            Event::Eof => return Err("repomd.xml has no primary metadata".to_owned()),
            _ => {}
        }
        buffer.clear();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Text {
    Name,
    Architecture,
    Summary,
}

#[derive(Default)]
struct Package {
    name: String,
    architecture: String,
    version: String,
    summary: String,
    size: Option<u64>,
}

/// Reads the primary data of the repository.
fn read_primary<R: std::io::BufRead>(
    source_reader: R,
    source: &str,
    sink: EntrySink<'_>,
) -> Result<(), String> {
    let mut xml = Reader::from_reader(source_reader);
    let mut buffer = Vec::new();
    let mut package: Option<Package> = None;
    let mut text: Option<Text> = None;
    let mut packages = 0_u64;
    loop {
        let event = xml
            .read_event_into(&mut buffer)
            .map_err(|error| error.to_string())?;
        match event {
            Event::Start(element) => {
                text = open_element(&element, &mut package).or(text);
            }
            Event::Empty(element) => {
                open_element(&element, &mut package);
            }
            Event::Text(content) => {
                if let (Some(package), Some(target)) = (package.as_mut(), text) {
                    let content = content.xml10_content();
                    field(package, target).push_str(&content);
                }
            }
            Event::GeneralRef(reference) => {
                if let (Some(package), Some(target)) = (package.as_mut(), text) {
                    let name: &str = reference.as_ref();
                    let character = reference
                        .resolve_char_ref()
                        .ok()
                        .flatten()
                        .or_else(|| predefined_entity(name));
                    if let Some(character) = character {
                        field(package, target).push(character);
                    }
                }
            }
            Event::CData(data) => {
                if let (Some(package), Some(target)) = (package.as_mut(), text) {
                    let content = data.xml10_content();
                    field(package, target).push_str(&content);
                }
            }
            Event::End(element) => match element.name().as_ref() {
                "name" | "arch" | "summary" => text = None,
                "package" => {
                    if let Some(finished) = package.take() {
                        packages += 1;
                        emit(finished, source, sink);
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    if packages == 0 {
        return Err("primary metadata has no packages".to_owned());
    }
    Ok(())
}

/// Applies the attributes of an element and returns the text field it opens.
fn open_element(element: &BytesStart<'_>, package: &mut Option<Package>) -> Option<Text> {
    match element.name().as_ref() {
        "package" => *package = Some(Package::default()),
        "name" if package.is_some() => return Some(Text::Name),
        "arch" if package.is_some() => return Some(Text::Architecture),
        "summary" if package.is_some() => return Some(Text::Summary),
        "version" => {
            if let Some(package) = package.as_mut() {
                package.version = evr(element);
            }
        }
        "size" => {
            if let Some(package) = package.as_mut() {
                package.size = size(element);
            }
        }
        _ => {}
    }
    None
}

/// Returns the field of the package that the target selects.
fn field(package: &mut Package, target: Text) -> &mut String {
    match target {
        Text::Name => &mut package.name,
        Text::Architecture => &mut package.architecture,
        Text::Summary => &mut package.summary,
    }
}

/// Returns the character of a predefined entity.
fn predefined_entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

/// Returns the version text of the element.
fn evr(element: &BytesStart<'_>) -> String {
    let epoch = attribute(element, "epoch").unwrap_or_default();
    let version = attribute(element, "ver").unwrap_or_default();
    let release = attribute(element, "rel");
    let mut text = String::new();
    if !epoch.is_empty() && epoch != "0" {
        text.push_str(&epoch);
        text.push(':');
    }
    text.push_str(&version);
    if let Some(release) = release.filter(|release| !release.is_empty()) {
        text.push('-');
        text.push_str(&release);
    }
    text
}

/// Returns the size of the package of the element.
fn size(element: &BytesStart<'_>) -> Option<u64> {
    let number = |name| attribute(element, name).and_then(|value| value.parse::<u64>().ok());
    number("installed")
        .filter(|installed| *installed > 0)
        .or_else(|| number("package"))
}

/// Emits the entry of the package.
fn emit(package: Package, source: &str, sink: EntrySink<'_>) {
    if package.name.is_empty() || package.architecture == SOURCE_ARCHITECTURE {
        return;
    }
    sink(IndexEntry {
        name: package.name,
        version: package.version,
        architecture: Some(package.architecture).filter(|arch| !arch.is_empty()),
        description: Some(package.summary).filter(|summary| !summary.is_empty()),
        size: package.size,
        source: source.to_owned(),
        phased: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: summary keeps character references and cdata.
    #[test]
    fn summary_keeps_character_references_and_cdata() {
        let primary = "<metadata><package type=\"rpm\"><name>tool</name><arch>x86_64</arch>\
            <version epoch=\"0\" ver=\"1\" rel=\"2\"/>\
            <summary>Tom&#39;s &#x26; &amp; <![CDATA[<raw>]]></summary></package></metadata>";
        let mut found = Vec::new();
        let mut sink = |entry: IndexEntry| found.push(entry);
        read_primary(primary.as_bytes(), "repo", &mut sink).expect("primary");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].description.as_deref(), Some("Tom's & & <raw>"));
    }

    /// Covers the case: strip hash removes only hexadecimal suffix.
    #[test]
    fn strip_hash_removes_only_hexadecimal_suffix() {
        assert_eq!(strip_hash("fedora-0123456789abcdef"), "fedora");
        assert_eq!(strip_hash("updates-testing"), "updates-testing");
        assert_eq!(strip_hash("plain"), "plain");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
