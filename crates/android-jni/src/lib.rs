use jni::objects::{JObject, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use std::fs;
use std::path::Path;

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

fn read_kernel_version() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .unwrap_or_else(|_| "Unavailable".to_string())
        .trim()
        .to_string()
}

fn read_cpu_core_count() -> String {
    std::thread::available_parallelism()
        .map(|count| count.get().to_string())
        .unwrap_or_else(|_| "Unknown".to_string())
}

fn check_kvm() -> &'static str {
    if Path::new("/dev/kvm").exists() {
        "Device detected (access not verified)"
    } else {
        "Not available"
    }
}

fn build_diagnostics() -> String {
    format!(
        "RUSTDROID DEVICE DIAGNOSTICS\n\n\
         ARCHITECTURE\n{}\n\n\
         CPU CORES AVAILABLE\n{}\n\n\
         CPU FEATURES\n{}\n\n\
         KERNEL VERSION\n{}\n\n\
         VIRTUALIZATION (KVM)\n{}\n\n\
         OPERATING SYSTEM\nAndroid\n\n\
         RUNTIME\nRust JNI\n\n\
         COMPATIBILITY LAYER\nDevelopment",
        std::env::consts::ARCH,
        read_cpu_core_count(),
        read_cpu_features(),
        read_kernel_version(),
        check_kvm()
    )
}

#[no_mangle]
pub extern "system" fn Java_com_rustydroid_app_MainActivity_nativeStatus(
    mut env: JNIEnv,
    _this: JObject,
) -> jstring {
    let status = build_diagnostics();

    env.new_string(status)
        .expect("Failed to create Java string")
        .into_raw()
}

#[no_mangle]
pub extern "system" fn Java_com_rustydroid_app_MainActivity_nativeDiagnostics(
    mut env: JNIEnv,
    _this: JObject,
) -> jstring {
    let diagnostics = build_diagnostics();

    env.new_string(diagnostics)
        .expect("Failed to create diagnostics string")
        .into_raw()
}

#[no_mangle]
pub extern "system" fn Java_com_rustydroid_app_MainActivity_inspectIpsw(
    mut env: JNIEnv,
    _this: JObject,
    path: JString,
) -> jstring {
    let result = (|| {
        let path: String = env.get_string(&path).map_err(|e| e.to_string())?.into();

        let info =
            rustdroid_firmware::ipsw::inspect_ipsw(&path).map_err(|e| e.to_string())?;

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
