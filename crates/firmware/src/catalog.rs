//! Apple's iTunes restore catalog. Lists only the current restore image per device.
use crate::Error;
use plist::Value;
use reqwest::{blocking::Client, header::CONTENT_LENGTH, redirect::Policy, Url};
use std::{io::Cursor, time::Duration};

pub const CATALOG_URL: &str = "https://s.mzstatic.com/version";

#[derive(Debug, Clone, PartialEq)]
pub struct Firmware {
    pub device: String,
    pub version: String,
    pub build: String,
    pub url: String,
    pub sha1: String,
}

fn https_on(u: &Url, hosts: &[&str]) -> bool {
    u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none()
        && u.host_str().is_some_and(|h| hosts.contains(&h))
}

pub fn is_firmware_url(u: &Url) -> bool {
    https_on(
        u,
        &[
            "updates.cdn-apple.com",
            "appldnld.apple.com",
            "secure-appldnld.apple.com",
        ],
    )
}

fn is_catalog_url(u: &Url) -> bool {
    https_on(u, &["s.mzstatic.com", "itunes.apple.com"])
}

/// Every redirect hop must pass `allow`.
pub(crate) fn client(allow: fn(&Url) -> bool) -> Result<Client, Error> {
    let policy = Policy::custom(move |a| {
        if allow(a.url()) && a.previous().len() < 5 {
            a.follow()
        } else {
            a.error("redirect refused")
        }
    });
    let builder = Client::builder()
        .redirect(policy)
        .timeout(Duration::from_secs(30));
    #[cfg(test)]
    let builder = builder.no_proxy();
    Ok(builder.build()?)
}

pub fn fetch(device: &str) -> Result<Vec<Firmware>, Error> {
    let res = client(is_catalog_url)?.get(CATALOG_URL).send()?;
    if !res.status().is_success() {
        return Err(Error::Status(res.status().as_u16()));
    }
    parse(&res.bytes()?, device)
}

fn valid(f: &Firmware) -> bool {
    let plain =
        |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.');
    plain(&f.version)
        && plain(&f.build)
        && f.sha1.len() == 40
        && f.sha1.bytes().all(|b| b.is_ascii_hexdigit())
        && Url::parse(&f.url).is_ok_and(|u| is_firmware_url(&u))
}

pub fn parse(bytes: &[u8], device: &str) -> Result<Vec<Firmware>, Error> {
    let root = Value::from_reader(Cursor::new(bytes))?;
    let versions = root
        .as_dictionary()
        .and_then(|d| d.get("MobileDeviceSoftwareVersionsByVersion"))
        .and_then(Value::as_dictionary)
        .ok_or(Error::Layout)?;
    let mut out: Vec<Firmware> = Vec::new();
    let (mut groups, mut rejected) = (0, 0);
    for group in versions.values() {
        let Some(devices) = group
            .as_dictionary()
            .and_then(|d| d.get("MobileDeviceSoftwareVersions"))
            .and_then(Value::as_dictionary)
        else {
            continue;
        };
        groups += 1;
        let Some(builds) = devices.get(device).and_then(Value::as_dictionary) else {
            continue;
        };
        for entry in builds.values() {
            let Some(r) = entry
                .as_dictionary()
                .and_then(|d| d.get("Restore"))
                .and_then(Value::as_dictionary)
            else {
                continue;
            };
            let text = |k: &str| {
                r.get(k)
                    .and_then(Value::as_string)
                    .unwrap_or_default()
                    .to_owned()
            };
            let fw = Firmware {
                device: device.into(),
                version: text("ProductVersion"),
                build: text("BuildVersion"),
                url: text("FirmwareURL"),
                sha1: text("FirmwareSHA1"),
            };
            if !valid(&fw) {
                rejected += 1;
            } else if !out.iter().any(|f| f.build == fw.build) {
                out.push(fw);
            }
        }
    }
    if groups == 0 {
        return Err(Error::Layout);
    }
    if out.is_empty() && rejected > 0 {
        return Err(Error::Rejected(rejected));
    }
    Ok(out)
}

/// Best effort: a failed HEAD must never block a download.
pub fn remote_size(url: &str) -> Option<u64> {
    let url = Url::parse(url).ok().filter(is_firmware_url)?;
    let res = client(is_firmware_url)
        .ok()?
        .head(url)
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    res.headers()
        .get(CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}
