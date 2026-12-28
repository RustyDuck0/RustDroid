use jni::objects::JObject;
use jni::sys::jstring;
use jni::JNIEnv;
use std::fs;

fn read_cpu_features() -> String {
    let cpuinfo = fs::read_to_string("/proc/cpuinfo")
        .unwrap_or_default();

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
