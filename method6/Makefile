ADB_DEVICE ?=

.PHONY: android-% windows-%

android-%:
	p=android t=$* && \
	  $(MAKE) -f Makefile-$${p}.mk $$t

windows-%:
	p=windows t=$* && \
	  $(MAKE) -f Makefile-$${p}.mk $$t
