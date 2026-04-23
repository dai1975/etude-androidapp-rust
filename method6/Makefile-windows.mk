RUST_BIN := method6-view
WINDOWS_TARGET := x86_64-pc-windows-gnu
OUTDIR ?= /mnt/d/d/tmp

.PHONY: check build run clean

check:
	cargo check -p method6 --bin $(RUST_BIN) --target $(WINDOWS_TARGET)

build:
	cargo build -p method6 --bin $(RUST_BIN) --target $(WINDOWS_TARGET) --release
	mkdir -p $(OUTDIR)
	cp ../target/$(WINDOWS_TARGET)/release/$(RUST_BIN).exe $(OUTDIR)/

run: build
	cmd.exe /C start "" "$$(wslpath -w $(OUTDIR))/$(RUST_BIN).exe"

clean:
	cargo clean
