use jni::objects::JObject;
use jni::sys::jstring;
use jni::JNIEnv;

#[no_mangle]
pub extern "system" fn Java_com_rustydroid_app_MainActivity_nativeStatus(
    mut env: JNIEnv,
    _this: JObject,
) -> jstring {
    env.new_string("RustDroid native runtime initialized")
        .expect("Failed to create Java string")
        .into_raw()
}
