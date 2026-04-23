ADB_DEVICE := $(shell adb devices | awk '/192.168.0.110/{print $$1}')

# base on https://github.com/bevyengine/bevy/tree/main/examples/mobile/android_basic
# note that cargo-apk declares to be deperecated and move to xbuild, but xbuild is abondoned after first minimal release without manifest support.


help:
	@echo "make <xbuild | xrun>"
	@echo ADB_DEVICE=$(ADB_DEVICE)

.PHONY: setup setup-windows setup-android fonts-setup

setup: windows-setup android-setup fonts-setup

fonts-setup:
	mkdir -p assets/fonts
	wget -qO assets/fonts/NotoSansJP-Regular.ttf https://github.com/notofonts/noto-cjk/raw/main/Sans/OTF/Japanese/NotoSansCJKjp-Regular.otf

windows-setup:
	sudo apt install gcc-mingw-w64-x86-64
	rustup target add x86_64-pc-windows-gnu

android-setup:
	sdkmanager "platform-tools"
	sdkmanager "build-tools;33.0.2"
	sdkmanager "ndk;27.3.13750724"
	sdkmanager "platforms;android-33"
	rustup target add aarch64-linux-android armv7-linux-androideabi
	cargo install cargo-apk

method3-client method3-host:
	cargo build --bin $@

android-build:
	cargo apk build --lib
android-run:
	cargo apk run --lib --device $(ADB_DEVICE)

windows-build:
	cargo build --bin method3-client --target x86_64-pc-windows-gnu
	cp ../target/x86_64-pc-windows-gnu/debug/method3-client.exe  /mnt/d/d/tmp/

