ADB_DEVICE ?= $(shell adb devices | awk '/192.168.0.110/{print $$1}')

.PHONY: android-% windows-%

android-%:
	p=$$(echo $@ | cut -d- -f1) t=$$(echo $@ | cut -d- -f2) && \
	  $(MAKE) -f Makefile-$${p}.mk $$t

windows-%:
	p=$$(echo $@ | cut -d- -f1) t=$$(echo $@ | cut -d- -f2) && \
	  $(MAKE) -f Makefile-$${p}.mk $$t
