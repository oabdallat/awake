# COPR "make srpm" source method. COPR runs `make srpm outdir=… spec=…` in a Fedora chroot that
# has network access, so the crates are vendored here and the RPM build itself runs offline.
top     := $(abspath $(dir $(lastword $(MAKEFILE_LIST)))/..)
outdir  ?= $(top)/target/srpm
version := $(shell sed -n 's/^version = "\(.*\)"/\1/p' $(top)/Cargo.toml | head -1)
tmp     := $(top)/target/copr

srpm:
	command -v cargo >/dev/null && command -v rpmbuild >/dev/null || dnf -y install cargo rpm-build
	rm -rf $(tmp) && mkdir -p $(tmp) $(outdir)
	tar -C $(top)/.. --exclude-vcs --exclude=target --exclude=.local \
	    --transform 's,^[^/]*,awake-$(version),' -czf $(tmp)/awake-$(version).tar.gz $(notdir $(top))
	cd $(top) && cargo vendor --locked --quiet $(tmp)/vendor >/dev/null
	tar -C $(tmp) -czf $(tmp)/awake-$(version)-vendor.tar.gz vendor
	sed 's/@VERSION@/$(version)/' $(top)/packaging/awake.spec > $(tmp)/awake.spec
	rpmbuild -bs --define '_sourcedir $(tmp)' --define '_srcrpmdir $(outdir)' $(tmp)/awake.spec

.PHONY: srpm
