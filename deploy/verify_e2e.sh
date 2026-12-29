#!/usr/bin/env bash
# NIBBLX FaultPlane Enterprise v4.1.0 — Live End-to-End Integration & Crash-Restart Verification
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
BIN="${1:-${ROOT_DIR}/faultplaned/target/release/faultplaned}"
PORT="${2:-19108}"
TOKEN="nibblx-e2e-token-998877665544332211"
KMS_KEY="0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
BACKING="/tmp/fp_e2e_v41_tier.bin"

rm -f "${BACKING}" "${BACKING}.manifest" "${BACKING}.manifest.tmp"

PID=""
cleanup() {
    if [[ -n "${PID}" ]] && kill -0 "${PID}" 2>/dev/null; then
        kill "${PID}" 2>/dev/null || true
        wait "${PID}" 2>/dev/null || true
    fi
}
trap cleanup EXIT

echo "[E2E 1/6] Booting faultplaned v4.1.0 with KMS key on 127.0.0.1:${PORT}..."
FAULTPLANE_API_TOKEN="${TOKEN}" \
FAULTPLANE_SIV_MASTER_KEY="${KMS_KEY}" \
FAULTPLANE_BACKING_PATH="${BACKING}" \
FAULTPLANE_CLUSTER_ROLE="standby" \
"${BIN}" serve "127.0.0.1:${PORT}" >/tmp/fp_e2e_server.log 2>&1 &
PID=$!
sleep 1

echo "[E2E 2/6] Verifying /healthz, /metrics, /api/v1/cluster/status, and HA promote..."
curl -fsS "http://127.0.0.1:${PORT}/healthz" | grep -q '"version":"4.1.0"'
curl -fsS "http://127.0.0.1:${PORT}/api/v1/cluster/status" | grep -q '"role":"standby"'
curl -fsS -X POST -H "Authorization: Bearer ${TOKEN}" "http://127.0.0.1:${PORT}/api/v1/cluster/promote" | grep -q '"role":"leader"'
curl -fsS "http://127.0.0.1:${PORT}/metrics" | grep -q 'faultplane_zpool_hits_total'

echo "[E2E 3/6] Triggering Tenant-Isolated Dedup Burst + REAP Batch Prefetch + SIV Checkpoint..."
curl -fsS -X POST -H "Authorization: Bearer ${TOKEN}" -d '{"vms":4,"pages":32}' "http://127.0.0.1:${PORT}/api/v1/control/dedup-burst" | grep -q '"tenant_isolation_blocks":'
curl -fsS -X POST -H "Authorization: Bearer ${TOKEN}" -d '{"vm_id":500,"pages":32}' "http://127.0.0.1:${PORT}/api/v1/control/reap-prefetch" | grep -q '"warmed_pages":32'
curl -fsS -X POST -H "Authorization: Bearer ${TOKEN}" -d '{}' "http://127.0.0.1:${PORT}/api/v1/control/checkpoint" | grep -q '"checkpoint_saved"'

echo "[E2E 4/6] Testing real CLI signed MAC heartbeat + 1024-bit Anti-Replay rejection..."
FAULTPLANE_API_TOKEN="${TOKEN}" "${BIN}" heartbeat "127.0.0.1:${PORT}" "bm-node-01" 101 | grep -q "200 OK"
if FAULTPLANE_API_TOKEN="${TOKEN}" "${BIN}" heartbeat "127.0.0.1:${PORT}" "bm-node-01" 101 >/dev/null 2>&1; then
    echo "[FAIL] Replayed sequence 101 was unexpectedly accepted!" >&2
    exit 1
fi
echo "[OK] Replayed sequence 101 cleanly rejected (409 Conflict)"

echo "[E2E 5/6] Simulating daemon restart and verifying SIV-authenticated cold manifest reload..."
kill "${PID}" && wait "${PID}" 2>/dev/null || true
PID=""

FAULTPLANE_API_TOKEN="${TOKEN}" \
FAULTPLANE_SIV_MASTER_KEY="${KMS_KEY}" \
FAULTPLANE_BACKING_PATH="${BACKING}" \
FAULTPLANE_CLUSTER_ROLE="leader" \
"${BIN}" serve "127.0.0.1:${PORT}" >/tmp/fp_e2e_server_restart.log 2>&1 &
PID=$!
sleep 1

STATE_JSON="$(curl -fsS "http://127.0.0.1:${PORT}/api/v1/state")"
echo "${STATE_JSON}" | python3 -c '
import json, sys
d = json.load(sys.stdin)
reloaded = d["stats"]["manifest_reloaded_pages"]
assert reloaded >= 128, f"Expected >=128 reloaded pages, got {reloaded}"
assert d["blackbox"]["verified"] is True
assert d["crypto"]["key_source"] == "kms-env"
print(f"[OK] Live restart verified: manifest_reloaded_pages={reloaded}, key_source=kms-env, blackbox=VERIFIED")
'

echo "[E2E 6/6] Validating Grafana JSON & installer script syntax..."
python3 -m json.tool "${SCRIPT_DIR}/grafana-dashboard.json" >/dev/null
bash -n "${SCRIPT_DIR}/install.sh"
"${SCRIPT_DIR}/install.sh" --dry-run >/dev/null

echo "=== ALL NIBBLX FAULTPLANE v4.1.0 END-TO-END PRODUCTION CHECKS PASSED (6/6) ==="
