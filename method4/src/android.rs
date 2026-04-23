use crate::app;
use dioxus::prelude::*;

#[cfg(target_os = "android")]
#[manganis::ffi("src/android_plugin")]
extern "Kotlin" {
    pub type Method4Plugin;

    pub fn start_capture_request(this: &Method4Plugin);
}

#[cfg(target_os = "android")]
pub fn get_plugin() -> Method4Plugin {
    let plugin = Method4Plugin::new().expect("fail to get plugin");
    return plugin;
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_example_method4_CaptureService_sendToRust(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    data: jni::objects::JByteArray,
) {
    if let Ok(bytes) = env.convert_byte_array(data) {
        log::info!("Rust Received Video Data: {} bytes", bytes.len());
    }
}
