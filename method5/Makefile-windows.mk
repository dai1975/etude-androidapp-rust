OUTDIR = /mnt/d/d/tmp

build: $(OUTDIR)/resources
	#MAKEPAD_PACKAGE_DIR=. cargo build --target x86_64-pc-windows-gnu --release
	cargo build --target x86_64-pc-windows-gnu --release
	cp ../target/x86_64-pc-windows-gnu/release/method5.exe $(OUTDIR)/
	#cp ../target/x86_64-pc-windows-gnu/debug/method5.exe $(OUTDIR)/

resources: $(OUTDIR)/resources

$(OUTDIR)/resources:
	mkdir -p $@
	cp -r ~/d/_fork/makepad/dev/widgets/resources/* $@




