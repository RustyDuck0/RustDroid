use jni::objects::JObject;
use jni::sys::jstring;
use jni::JNIEnv;

#[no_mangle]
pub extern "system" fn Java_com_rustydroid_app_MainActivity_nativeStatus(
    mut env: JNIEnv,
    _this: JObject,
) -> jstring {
    let architecture = std::env::consts::ARCH;

    let status = format!(
        "RustDroid native runtime initialized\n\
         Architecture: {}\n\
         Operating system: Android\n\
         Runtime: Rust JNI\n\
         CPU backend: ARM64\n\
         Compatibility layer: Development",
        architecture
    );

    env.new_string(status)
        .expect("Failed to create Java string")
        .into_raw()
}
