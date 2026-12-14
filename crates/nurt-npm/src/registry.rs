// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-npm::registry
// Responsibility:   The client of the npm registry: package documents, tarballs and the cache.
// Dependencies:     ureq, url, serde_json, crate::config, crate::integrity, crate::semver
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The client of the registry.
//!
//! A package document comes from `GET <registry><name>` with the header
//! `Accept: application/vnd.npm.install-v1+json` (the abbreviated document);
//! `view` asks for the full document. The name of a scoped package is sent as
//! `@scope%2fname`. A request carries `Authorization: Bearer <token>` when
//! the settings hold a token for the registry. Documents are kept in memory
//! for the run; tarballs are kept in the cache directory under the SHA-512 of
//! their content, so a second installation reads the disk. A failed request
//! is tried three times.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use crate::config::Config;
use crate::integrity;
use crate::semver::Range;

/// The version chosen from a package document.
#[derive(Debug, Clone)]
pub struct Resolved {
    /// The name in the registry.
    pub name: String,
    /// The version.
    pub version: String,
    /// The URL of the tarball.
    pub tarball: String,
    /// The integrity string, or the `sha1-` form of the shasum.
    pub integrity: Option<String>,
    /// The hexadecimal SHA-1.
    pub shasum: Option<String>,
    /// The manifest of the version.
    pub manifest: serde_json::Map<String, Value>,
}

/// The client of the registry.
pub struct Registry {
    config: Config,
    agent: ureq::Agent,
    documents: HashMap<String, Value>,
    offline: bool,
}

/// Encodes the slash of a scoped name.
fn encode_name(name: &str) -> String {
    name.replace('/', "%2f")
}

impl Registry {
    /// A client with the settings `config`.
    #[must_use]
    pub fn new(config: &Config) -> Registry {
        let agent_config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(300)))
            .user_agent(format!(
                "npm/10.9.2 node/v22.12.0 {} {} nurt/{}",
                std::env::consts::OS,
                std::env::consts::ARCH,
                env!("CARGO_PKG_VERSION")
            ))
            .build();
        Registry {
            config: config.clone(),
            agent: ureq::Agent::new_with_config(agent_config),
            documents: HashMap::new(),
            offline: config.flag("offline"),
        }
    }

    /// The settings of the client.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Fetches the URL and returns the body, failing when the registry is offline.
    fn get(&self, url: &str, accept: &str) -> Result<Vec<u8>, String> {
        if self.offline {
            return Err(format!("{url}: the request is not allowed with --offline"));
        }
        let mut last = String::new();
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(500 * attempt));
            }
            let mut request = self.agent.get(url).header("Accept", accept);
            if let Some(token) = self.config.token_for(url) {
                request = request.header("Authorization", &format!("Bearer {token}"));
            }
            match request.call() {
                Ok(mut response) => {
                    let status = response.status().as_u16();
                    let mut body = Vec::new();
                    let read = response.body_mut().as_reader().read_to_end(&mut body);
                    if let Err(error) = read {
                        last = format!("{url}: {error}");
                        continue;
                    }
                    match status {
                        200..=299 => return Ok(body),
                        404 => return Err(format!("404 Not Found - GET {url}")),
                        401 | 403 => {
                            return Err(format!(
                                "{status} - GET {url}: the registry refused the access; set a token with `npm config set //<host>/:_authToken <token>`"
                            ));
                        }
                        _ => last = format!("{status} - GET {url}"),
                    }
                }
                Err(error) => last = format!("GET {url}: {error}"),
            }
        }
        Err(last)
    }

    /// Sends `body` as JSON with `POST` to the path `path` of the default registry.
    ///
    /// # Errors
    ///
    /// The message of a failed request.
    pub fn post_json(&self, path: &str, body: &Value) -> Result<Value, String> {
        if self.offline {
            return Err(format!("{path}: the request is not allowed with --offline"));
        }
        let url = format!(
            "{}{}",
            self.config.registry_for(""),
            path.trim_start_matches('/')
        );
        let mut request = self
            .agent
            .post(&url)
            .header("Content-Type", "application/json");
        if let Some(token) = self.config.token_for(&url) {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
        let mut response = request
            .send(body.to_string())
            .map_err(|error| format!("POST {url}: {error}"))?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|error| format!("POST {url}: {error}"))?;
        if !(200..300).contains(&status) {
            return Err(format!("{status} - POST {url}"));
        }
        serde_json::from_str(&text).map_err(|error| format!("POST {url}: {error}"))
    }

    /// The package document of `name`; `full` asks for the whole document.
    ///
    /// # Errors
    ///
    /// The message of a failed request or of an invalid document.
    pub fn document(&mut self, name: &str, full: bool) -> Result<Value, String> {
        let key = format!("{}{name}", if full { "full:" } else { "" });
        if let Some(document) = self.documents.get(&key) {
            return Ok(document.clone());
        }
        let url = format!("{}{}", self.config.registry_for(name), encode_name(name));
        let accept = if full {
            "application/json"
        } else {
            "application/vnd.npm.install-v1+json; q=1.0, application/json; q=0.8, */*"
        };
        let body = self.get(&url, accept)?;
        let document: Value = serde_json::from_slice(&body)
            .map_err(|error| format!("{url}: invalid package document: {error}"))?;
        self.documents.insert(key, document.clone());
        Ok(document)
    }

    /// The version of `name` that satisfies the range or the tag `wanted`.
    ///
    /// A tag names its version; a range takes the version of the tag
    /// `latest` when it satisfies the range, else the highest satisfying one,
    /// as npm does. Deprecated versions are taken only when nothing else fits.
    ///
    /// # Errors
    ///
    /// The message when no version fits.
    pub fn resolve(&mut self, name: &str, wanted: &str) -> Result<Resolved, String> {
        let document = self.document(name, false)?;
        let versions = document
            .get("versions")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("{name}: the package document has no versions"))?;
        let tags = document.get("dist-tags").and_then(Value::as_object);
        let chosen = if let Some(range) = Range::parse(wanted) {
            let latest = tags
                .and_then(|tags| tags.get("latest"))
                .and_then(Value::as_str)
                .filter(|latest| {
                    crate::semver::Version::parse(latest)
                        .is_some_and(|version| range.matches(&version))
                });
            let live = versions
                .iter()
                .filter(|(_, manifest)| manifest.get("deprecated").is_none())
                .map(|(version, _)| version.as_str());
            latest
                .map(str::to_owned)
                .or_else(|| range.max_satisfying(live).map(str::to_owned))
                .or_else(|| {
                    range
                        .max_satisfying(versions.keys().map(String::as_str))
                        .map(str::to_owned)
                })
        } else {
            tags.and_then(|tags| tags.get(wanted))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let version =
            chosen.ok_or_else(|| format!("No matching version found for {name}@{wanted}"))?;
        let manifest = versions
            .get(&version)
            .and_then(Value::as_object)
            .cloned()
            .ok_or_else(|| format!("{name}@{version}: missing from the package document"))?;
        let dist = manifest.get("dist").and_then(Value::as_object);
        let text = |key: &str| {
            dist.and_then(|dist| dist.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let tarball = text("tarball")
            .ok_or_else(|| format!("{name}@{version}: the version has no tarball"))?;
        Ok(Resolved {
            name: name.to_owned(),
            version,
            tarball,
            integrity: text("integrity"),
            shasum: text("shasum"),
            manifest,
        })
    }

    /// Returns the path of the cache file for the integrity value.
    fn cache_file(&self, integrity: &str) -> PathBuf {
        let mut safe: String = integrity
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        safe.truncate(120);
        self.config.cache_dir().join("tarballs").join(safe)
    }

    /// The content of the tarball at `url`, verified against `integrity` or
    /// `shasum`; from the cache when it holds the tarball.
    ///
    /// # Errors
    ///
    /// The message of a failed download or of a mismatched hash.
    pub fn tarball(
        &self,
        url: &str,
        integrity: Option<&str>,
        shasum: Option<&str>,
    ) -> Result<Vec<u8>, String> {
        if let Some(integrity) = integrity {
            let file = self.cache_file(integrity);
            if let Ok(data) = std::fs::read(&file)
                && integrity::verify(&data, Some(integrity), None)
            {
                return Ok(data);
            }
        }
        if let Some(path) = url.strip_prefix("file://") {
            return std::fs::read(path).map_err(|error| format!("{path}: {error}"));
        }
        let data = self.get(url, "application/octet-stream")?;
        if !integrity::verify(&data, integrity, shasum) {
            return Err(format!(
                "EINTEGRITY: the tarball {url} does not match its integrity {}",
                integrity.or(shasum).unwrap_or("")
            ));
        }
        let key = integrity::sha512(&data);
        let file = self.cache_file(&key);
        if let Some(parent) = file.parent()
            && std::fs::create_dir_all(parent).is_ok()
        {
            std::fs::write(&file, &data).ok();
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: scoped names are encoded.
    #[test]
    fn scoped_names_are_encoded() {
        assert_eq!(encode_name("@types/node"), "@types%2fnode");
        assert_eq!(encode_name("lodash"), "lodash");
    }

    /// Covers the case: versions follow latest then the highest match.
    #[test]
    fn versions_follow_latest_then_the_highest_match() {
        let mut registry = Registry::new(&Config::default());
        let document = serde_json::json!({
            "dist-tags": {"latest": "1.2.0", "next": "2.0.0-rc.1"},
            "versions": {
                "1.1.0": {"dist": {"tarball": "u110"}},
                "1.2.0": {"dist": {"tarball": "u120"}},
                "1.3.0": {"dist": {"tarball": "u130"}},
                "2.0.0-rc.1": {"dist": {"tarball": "u2"}}
            }
        });
        registry.documents.insert("pkg".into(), document);
        assert_eq!(registry.resolve("pkg", "^1.0.0").unwrap().version, "1.2.0");
        assert_eq!(registry.resolve("pkg", "~1.3").unwrap().version, "1.3.0");
        assert_eq!(registry.resolve("pkg", "next").unwrap().tarball, "u2");
        assert!(registry.resolve("pkg", "^3").is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
