RUST_LIB := method5
ANDROID_PACKAGE_NAME = dev.dai1975.method5
ANDROID_APP_LABEL = method5

ARCHS := arm64-v8a
API=29 # MediaProjection
# note about in app/build.gradle
#   compileSdk=34  for Media Projection notification
#   targetSdk=34   for Store minimal requirements
#   minSdk=29      match with Rust config

.PHONY: all build-rust build-android install clean

all: build

setup:
	rustup target install aarch64-linux-android
	cargo makepad install-toolchain --full-ndk

build:
	cargo-makepad android build -p $(RUST_LIB) --release

run:
	#cargo-makepad android  --package-name=$(ANDROID_PACKAGE_NAME) --app-label=$(ANDROID_APP_LABEL) run -p $(RUST_LIB) --release
	STUDIO="" cargo-makepad android run -p $(RUST_LIB) --release


log:
	#adb logcat -s METHOD4
	adb logcat |grep method5

clean:
	cargo clean
