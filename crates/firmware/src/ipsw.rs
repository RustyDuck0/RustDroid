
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
    pub product_types: Vec<String>,
    pub device_classes: Vec<String>,
    pub chip_ids: Vec<String>,
    pub board_ids: Vec<String>,
    pub identity_count: usize,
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

    let root = plist.as_dictionary().ok_or_else(|| {
        IpswError::InvalidManifest("Root is not a dictionary".into())
    })?;

    let product_version = get_string(root, "ProductVersion")?;
    let build_version = get_string(root, "ProductBuildVersion")?;

    let identities = root
        .get("BuildIdentities")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            IpswError::InvalidManifest("BuildIdentities missing".into())
        })?;

    let mut product_types = Vec::new();
    let mut device_classes = Vec::new();
    let mut chip_ids = Vec::new();
    let mut board_ids = Vec::new();
    let mut component_count = 0;

    for identity in identities {
        let Some(identity) = identity.as_dictionary() else {
            continue;
        };

        if let Some(info) = identity.get("Info").and_then(Value::as_dictionary) {
            collect_string(info, "ProductType", &mut product_types);
            collect_string(info, "DeviceClass", &mut device_classes);
        }

        if let Some(manifest) = identity
            .get("Manifest")
            .and_then(Value::as_dictionary)
        {
            component_count += manifest.len();
        }

        if let Some(ap) = identity.get("ApChipID") {
            collect_value(ap, &mut chip_ids);
        }

        if let Some(ap) = identity.get("ApBoardID") {
            collect_value(ap, &mut board_ids);
        }
    }

    Ok(FirmwareInfo {
        product_version,
        build_version,
        product_types,
        device_classes,
        chip_ids,
        board_ids,
        identity_count: identities.len(),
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
            IpswError::InvalidManifest(format!("{key} missing or invalid"))
        })
}

fn collect_string(
    dictionary: &plist::Dictionary,
    key: &str,
    output: &mut Vec<String>,
) {
    if let Some(value) = dictionary.get(key).and_then(Value::as_string) {
        let value = value.to_string();

        if !output.contains(&value) {
            output.push(value);
        }
    }
}

fn collect_value(value: &Value, output: &mut Vec<String>) {
    let text = match value {
        Value::String(value) => value.clone(),
        Value::Integer(value) => value.to_string(),
        _ => return,
    };

    if !output.contains(&text) {
        output.push(text);
    }
}
