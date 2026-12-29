# SPDX-License-Identifier: GPL-2.0
CLANG ?= clang
GCC ?= gcc
BPF_CFLAGS := -O2 -g -target bpf -D__BPF__ -Wall -Wextra -Iinclude

.PHONY: all bpf syntax-check clean

all: syntax-check

# Run on target Linux v6.17+ bpf_fault kernel host with clang & vmlinux.h generated via bpftool
bpf: build/snapshot_cow.bpf.o build/tiering_fault.bpf.o

build:
	mkdir -p build

build/%.bpf.o: src/%.bpf.c include/bpf_fault_uapi.h | build
	$(CLANG) $(BPF_CFLAGS) -c $< -o $@

# Host C syntax/ABI check without requiring vmlinux.h or clang
syntax-check:
	$(GCC) -std=gnu11 -fsyntax-only -Wall -Wextra -Iinclude src/snapshot_cow.bpf.c
	$(GCC) -std=gnu11 -fsyntax-only -Wall -Wextra -Iinclude src/tiering_fault.bpf.c
	@echo "[ebpf-progs] C syntax & ABI checks PASSED"

clean:
	rm -rf build
