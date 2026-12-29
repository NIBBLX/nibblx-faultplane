.PHONY: all build test test-sanitizers bench qemu-live clean

all: build test

build:
	$(MAKE) -C ebpf-progs syntax-check
	$(MAKE) -C engine-io lib
	$(MAKE) -C bench-harness all
	$(MAKE) -C qemu-bridge all
	cd faultplaned && cargo build --release

test: build
	$(MAKE) -C engine-io test
	cd faultplaned && cargo test --release
	./faultplaned/target/release/faultplaned self-test

test-sanitizers:
	$(MAKE) -C engine-io test-asan
	$(MAKE) -C engine-io test-tsan

bench: build
	$(MAKE) -C bench-harness run

qemu-live: build
	bash ./deploy/verify_qemu_live.sh

clean:
	$(MAKE) -C ebpf-progs clean
	$(MAKE) -C engine-io clean
	$(MAKE) -C bench-harness clean
	$(MAKE) -C qemu-bridge clean
	cd faultplaned && cargo clean
