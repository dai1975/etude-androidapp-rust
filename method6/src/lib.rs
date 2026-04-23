slint::include_modules!();

pub fn run() -> Result<(), slint::PlatformError> {
    let app = AppWindow::new()?;
    app.run()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    slint::android::init(app).expect("failed to initialize Slint Android backend");
    run().expect("failed to run method6");
}
