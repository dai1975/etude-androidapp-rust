PACKAGE_NAME := com.example.method4
JNI_LIBS_DIR := app/src/main/jniLibs
RUST_LIB := method4

ARCHS := arm64-v8a
API=29 # MediaProjection
# note about in app/build.gradle
#   compileSdk=34  for Media Projection notification
#   targetSdk=34   for Store minimal requirements
#   minSdk=29      match with Rust config

.PHONY: all build-rust build-android install clean

all: build

setup:
	sudo apt install cmake ninja-build
	rustup target install aarch64-linux-android

build:
	rm -rf ../target/dx/method4-view/release/android/app
	dx build --platform android --target aarch64-linux-android --release

run:
	dx serve --platform android --target aarch64-linux-android --release


log:
	adb logcat -s METHOD4

gradle:
	(cd ../target/dx/method4-view/release/android/app && ./gradlew assembleDebug --stacktrace --info)

clean:
	cargo clean
	./gradlew clean
	rm -rf $(JNI_LIBS_DIR)/*/lib$(RUST_LIB).so
