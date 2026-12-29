#!/usr/bin/env bash
# FaultPlane Enterprise v2.0.0 — Reproducible Ubuntu 24.04 LTS Kernel Builder for bpf_fault
# Target Host: Dedicated Bare-Metal KVM Server (e.g., Hetzner AX102-1 / OVHcloud Advance-4)
# Kernel Base: Linux v6.17 + SOSP 2026 bpf_fault patchset (rebase-ready for Linux 7.x LTS)
set -euo pipefail

KERNEL_REPO="https://github.com/bpf-fault/bpf-fault.git"
BUILD_DIR="${1:-/opt/faultplane-kernel-build}"
JOBS="$(nproc)"

echo "[FaultPlane] Preparing reproducible bpf_fault Ubuntu 24.04 .deb kernel build in ${BUILD_DIR}"
sudo apt-get update
sudo apt-get install -y \
    build-essential bc bison flex libssl-dev libelf-dev dwarves \
    clang llvm lld pahole pkg-config debhelper dpkg-dev git rsync kmod cpio zstd

mkdir -p "${BUILD_DIR}"
cd "${BUILD_DIR}"

if [ ! -d "bpf-fault" ]; then
    git clone --depth 1 "${KERNEL_REPO}" bpf-fault
fi

cd bpf-fault
if [ -d "linux" ]; then
    cd linux
fi

cp /boot/config-"$(uname -r)" .config || make defconfig

# Required Enterprise Kernel Config Flags
scripts/config --enable CONFIG_BPF
scripts/config --enable CONFIG_BPF_SYSCALL
scripts/config --enable CONFIG_BPF_JIT
scripts/config --enable CONFIG_DEBUG_INFO_BTF
scripts/config --enable CONFIG_USERFAULTFD
scripts/config --enable CONFIG_IO_URING
scripts/config --enable CONFIG_PSI
scripts/config --enable CONFIG_TRANSPARENT_HUGEPAGE
scripts/config --enable CONFIG_MEMCG
scripts/config --disable CONFIG_SYSTEM_TRUSTED_KEYS
scripts/config --disable CONFIG_SYSTEM_REVOCATION_KEYS
make olddefconfig

echo "[FaultPlane] Building signed-ready Ubuntu .deb packages with ${JOBS} parallel jobs..."
make -j"${JOBS}" bindeb-pkg LOCALVERSION=-faultplane-v2

echo "[FaultPlane] Build complete. Install on bare-metal KVM node via:"
echo "  sudo dpkg -i ../linux-image-*faultplane-v2*.deb ../linux-headers-*faultplane-v2*.deb"
echo "  sudo update-grub && sudo reboot"
echo "[FaultPlane] After reboot, verify /sys/kernel/btf/vmlinux and run: faultplaned probe"
