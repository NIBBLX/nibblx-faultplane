#!/usr/bin/env bash
# NIBBLX FaultPlane Enterprise v4.1.0 — Production Zero-Touch Linux Installer
# Usage:
#   sudo ./deploy/install.sh            # Build, verify, and install systemd service + 256-bit keys
#   ./deploy/install.sh --dry-run       # Validate toolchain, config paths, and plan without root changes
set -euo pipefail

DRY_RUN=0
if [[ "${1:-}" == "--dry-run" ]]; then
    DRY_RUN=1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

echo "[nibblx-install] NIBBLX FaultPlane Enterprise v4.1.0 Installer (dry_run=${DRY_RUN})"

for cmd in gcc g++ cargo make openssl; do
    if ! command -v "${cmd}" >/dev/null 2>&1; then
        echo "[ERROR] Required tool missing: ${cmd}" >&2
        exit 1
    fi
done
echo "[OK] Toolchain verified: gcc, g++, cargo, make, openssl"

if [[ "${DRY_RUN}" -eq 1 ]]; then
    echo "[DRY-RUN] Would run: cd ${ROOT_DIR} && RUSTFLAGS='-D warnings' make test"
    echo "[DRY-RUN] Would create user/group 'faultplane' and directories /var/lib/faultplane, /etc/nibblx (0700)"
    echo "[DRY-RUN] Would generate 256-bit CSPRNG FAULTPLANE_API_TOKEN & FAULTPLANE_SIV_MASTER_KEY into /etc/nibblx/faultplane.env (0600)"
    echo "[DRY-RUN] Would install /usr/local/bin/faultplaned and /etc/systemd/system/faultplaned.service"
    echo "[DRY-RUN] Would enable & start faultplaned.service bound strictly to 127.0.0.1:9108"
    exit 0
fi

if [[ "${EUID}" -ne 0 ]]; then
    echo "[ERROR] Please run as root (sudo ./deploy/install.sh) or use --dry-run" >&2
    exit 1
fi

echo "[1/5] Building and running full release test suite..."
(cd "${ROOT_DIR}" && RUSTFLAGS="-D warnings" make test)

echo "[2/5] Creating dedicated least-privilege service account and directories..."
if ! id -u faultplane >/dev/null 2>&1; then
    useradd --system --no-create-home --shell /usr/sbin/nologin faultplane
fi
install -d -m 0700 -o faultplane -g faultplane /var/lib/faultplane /run/faultplane /etc/nibblx

echo "[3/5] Provisioning 256-bit CSPRNG keys (preserving existing /etc/nibblx/faultplane.env if present)..."
ENV_FILE="/etc/nibblx/faultplane.env"
if [[ ! -f "${ENV_FILE}" ]]; then
    API_TOK="$(openssl rand -hex 32)"
    SIV_KEY="$(openssl rand -hex 32)"
    cat > "${ENV_FILE}" <<EOF
FAULTPLANE_API_TOKEN=${API_TOK}
FAULTPLANE_SIV_MASTER_KEY=${SIV_KEY}
FAULTPLANE_BACKING_PATH=/var/lib/faultplane/cold_tier.bin
FAULTPLANE_CLUSTER_ROLE=leader
EOF
    chown faultplane:faultplane "${ENV_FILE}"
    chmod 0600 "${ENV_FILE}"
    echo "[OK] Generated fresh 256-bit API token and KMS SIV master key in ${ENV_FILE}"
else
    echo "[OK] Preserved existing ${ENV_FILE}"
fi

echo "[4/5] Installing binary and hardened systemd unit..."
install -m 0755 "${ROOT_DIR}/faultplaned/target/release/faultplaned" /usr/local/bin/faultplaned
install -m 0644 "${ROOT_DIR}/deploy/faultplaned.service" /etc/systemd/system/faultplaned.service
systemctl daemon-reload
systemctl enable --now faultplaned.service

echo "[5/5] Verifying live health endpoint on 127.0.0.1:9108..."
sleep 1
curl -fsS http://127.0.0.1:9108/healthz
echo "[DONE] NIBBLX FaultPlane Enterprise v4.1.0 is active. Configure deploy/nginx-mtls.conf for external TLS 1.3 + mTLS."
