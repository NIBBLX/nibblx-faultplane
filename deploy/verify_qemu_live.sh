#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BRIDGE_BIN="${ROOT_DIR}/qemu-bridge/build/faultplane-qemu"
RAM_FILE="/dev/shm/fp_qemu_live_$$.ram"
QMP_SOCK="/tmp/fp_qemu_live_$$.qmp"
L2_FILE="/tmp/fp_qemu_l2_$$.bin"
QEMU_PID=""

cleanup() {
    if [[ -n "${QEMU_PID}" ]] && kill -0 "${QEMU_PID}" 2>/dev/null; then
        kill "${QEMU_PID}" 2>/dev/null || true
        wait "${QEMU_PID}" 2>/dev/null || true
    fi
    rm -f "${RAM_FILE}" "${QMP_SOCK}" "${L2_FILE}" "${L2_FILE}.manifest"
}
trap cleanup EXIT

if ! command -v qemu-system-x86_64 >/dev/null 2>&1; then
    echo "[ERR] qemu-system-x86_64 not found. Install qemu-system-x86 first."
    exit 1
fi

if [[ ! -x "${BRIDGE_BIN}" ]]; then
    echo "[INFO] Building engine-io and qemu-bridge..."
    make -C "${ROOT_DIR}/engine-io" lib
    make -C "${ROOT_DIR}/qemu-bridge" all
fi

echo "[1/3] Launching real qemu-system-x86_64 (64 MiB shared guest RAM + QMP)..."
qemu-system-x86_64 \
    -machine pc,memory-backend=mem0 \
    -m 64M \
    -object "memory-backend-file,id=mem0,size=64M,mem-path=${RAM_FILE},share=on,prealloc=on" \
    -qmp "unix:${QMP_SOCK},server,nowait" \
    -display none \
    -serial none \
    -monitor none \
    -nodefaults &
QEMU_PID=$!

for _ in $(seq 1 50); do
    [[ -S "${QMP_SOCK}" && -f "${RAM_FILE}" ]] && break
    sleep 0.1
done

if [[ ! -S "${QMP_SOCK}" ]]; then
    echo "[ERR] QEMU QMP socket did not appear"
    exit 1
fi

# Give SeaBIOS / guest firmware a moment to initialize guest physical RAM
sleep 0.5

EXTRA_ARGS=()
if [[ -n "${FAULTPLANE_CONTROL_PLANE:-}" && -n "${FAULTPLANE_API_TOKEN:-}" ]]; then
    EXTRA_ARGS+=(--control-plane "${FAULTPLANE_CONTROL_PLANE}" --token "${FAULTPLANE_API_TOKEN}" --node-id "qemu-live-vm-101")
fi

echo "[2/3] Attaching NIBBLX FaultPlane v4.2.0 Bridge to live QEMU PID=${QEMU_PID}..."
"${BRIDGE_BIN}" \
    --pid "${QEMU_PID}" \
    --qmp "${QMP_SOCK}" \
    --ram-file "${RAM_FILE}" \
    --tier-path "${L2_FILE}" \
    --vm-id 101 \
    --tenant-id 1 \
    --zpool-pages 4096 \
    "${EXTRA_ARGS[@]}"

echo "[3/3] Live QEMU integration verification PASSED."
