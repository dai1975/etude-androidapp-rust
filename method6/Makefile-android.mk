RUST_LIB := method6
ANDROID_TARGET := aarch64-linux-android
ANDROID_SDK_ROOT ?= $(if $(ANDROID_HOME),$(ANDROID_HOME),/home/dai/android-sdk)
ANDROID_NDK ?= $(if $(ANDROID_NDK_HOME),$(ANDROID_NDK_HOME),$(firstword $(wildcard $(ANDROID_SDK_ROOT)/ndk/*)))

export ANDROID_SDK_ROOT
export ANDROID_HOME := $(ANDROID_SDK_ROOT)
export ANDROID_NDK

ifdef ADB_DEVICE
ADB_DEVICE_ARG := --device $(ADB_DEVICE)
endif

.PHONY: setup check build build-release run run-release log clean

setup:
	rustup target install $(ANDROID_TARGET)

check:
	cargo check -p $(RUST_LIB) --target $(ANDROID_TARGET)

build:
	cargo apk build -p $(RUST_LIB) --lib --target $(ANDROID_TARGET)

build-release:
	cargo apk build -p $(RUST_LIB) --lib --target $(ANDROID_TARGET) --release

run:
	cargo apk run -p $(RUST_LIB) --lib --target $(ANDROID_TARGET) $(ADB_DEVICE_ARG)

run-release:
	cargo apk run -p $(RUST_LIB) --lib --target $(ANDROID_TARGET) --release $(ADB_DEVICE_ARG)

log:
	adb $(if $(ADB_DEVICE),-s $(ADB_DEVICE)) logcat | grep method6

clean:
	cargo clean
