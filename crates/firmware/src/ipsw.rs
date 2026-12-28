
use plist::Value;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use thiserror::Error;
use zip::ZipArchive;

#[derive(Debug, Error)]
pub enum IpswError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),

    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("Invalid plist: {0}")]
    Plist(#[from] plist::Error),

    #[error("BuildManifest.plist not found")]
    ManifestNotFound,

    #[error("Invalid manifest structure: {0}")]
    InvalidManifest(String),
}

#[derive(Debug, Clone)]
pub struct FirmwareInfo {
    pub product_version: String,
    pub build_version: String,
    pub device_identifiers: Vec<String>,
    pub component_count: usize,
}

pub fn inspect_ipsw<P: AsRef<Path>>(path: P) -> Result<FirmwareInfo, IpswError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;

    let mut manifest = archive
        .by_name("BuildManifest.plist")
        .map_err(|_| IpswError::ManifestNotFound)?;

    let mut contents = Vec::new();
    manifest.read_to_end(&mut contents)?;

    let plist = Value::from_reader(contents.as_slice())?;

    let root = plist
        .as_dictionary()
        .ok_or_else(|| IpswError::InvalidManifest(
            "Root is not a dictionary".into()
        ))?;

    let product_version = get_string(root, "ProductVersion")?;
    let build_version = get_string(root, "ProductBuildVersion")?;

    let identities = root
        .get("BuildIdentities")
        .and_then(Value::as_array)
        .ok_or_else(|| IpswError::InvalidManifest(
            "BuildIdentities missing".into()
        ))?;

    let mut device_identifiers = Vec::new();
    let mut component_count = 0;

    for identity in identities {
        let Some(identity) = identity.as_dictionary() else {
            continue;
        };

        if let Some(info) = identity.get("Info").and_then(Value::as_dictionary) {
            if let Some(device) = info
                .get("DeviceClass")
                .and_then(Value::as_string)
            {
                let device = device.to_string();

                if !device_identifiers.contains(&device) {
                    device_identifiers.push(device);
                }
            }
        }

        if let Some(manifest) = identity
            .get("Manifest")
            .and_then(Value::as_dictionary)
        {
            component_count += manifest.len();
        }
    }

    Ok(FirmwareInfo {
        product_version,
        build_version,
        device_identifiers,
        component_count,
    })
}

fn get_string(
    dictionary: &plist::Dictionary,
    key: &str,
) -> Result<String, IpswError> {
    dictionary
        .get(key)
        .and_then(Value::as_string)
        .map(str::to_owned)
        .ok_or_else(|| {
            IpswError::InvalidManifest(
                format!("{key} missing or invalid")
            )
        })
}
