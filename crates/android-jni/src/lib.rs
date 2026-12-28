use jni::objects::{JObject, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use std::fs;

fn read_cpu_features() -> String {
    let cpuinfo = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();

    for line in cpuinfo.lines() {
        if line.starts_with("Features") {
            if let Some((_, features)) = line.split_once(':') {
                return features.trim().to_string();
            }
        }
    }

    "Unavailable".to_string()
}

#[no_mangle]
pub extern "system" fn Java_com_rustydroid_app_MainActivity_nativeStatus(
    mut env: JNIEnv,
    _this: JObject,
) -> jstring {
    let status = format!(
        "RustDroid native runtime initialized\n\
         Architecture: {}\n\
         Operating system: Android\n\
         Runtime: Rust JNI\n\
         CPU backend: ARM64\n\
         CPU Features: {}\n\
         Compatibility layer: Development",
        std::env::consts::ARCH,
        read_cpu_features()
    );

    env.new_string(status)
        .expect("Failed to create Java string")
        .into_raw()
}

#[no_mangle]
pub extern "system" fn Java_com_rustydroid_app_MainActivity_inspectIpsw(
    mut env: JNIEnv,
    _this: JObject,
    path: JString,
) -> jstring {
    let result = (|| {
        let path: String = env
            .get_string(&path)
            .map_err(|e| e.to_string())?
            .into();

        let info = rustdroid_firmware::ipsw::inspect_ipsw(&path)
            .map_err(|e| e.to_string())?;

        Ok::<String, String>(format!(
            "iOS VERSION\n{}\n\n\
             BUILD VERSION\n{}\n\n\
             PRODUCT TYPES\n{}\n\n\
             DEVICE CLASSES\n{}\n\n\
             CHIP IDS\n{}\n\n\
             BOARD IDS\n{}\n\n\
             BUILD IDENTITIES\n{}\n\n\
             COMPONENTS\n{}",
            info.product_version,
            info.build_version,
            info.product_types.join(", "),
            info.device_classes.join(", "),
            info.chip_ids.join(", "),
            info.board_ids.join(", "),
            info.identity_count,
            info.component_count
        ))
    })()
    .unwrap_or_else(|e| format!("IPSW inspection failed:\n{e}"));

    env.new_string(result)
        .expect("Failed to create Java string")
        .into_raw()
}
