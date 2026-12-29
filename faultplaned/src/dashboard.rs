pub const NIBBLX_LOGO_PNG: &[u8] = include_bytes!("../assets/nibblx-logo-white.png");
pub const NIBBLX_ICON_PNG: &[u8] = include_bytes!("../assets/nibblx-icon.png");

pub fn dashboard_html() -> String {
    let template = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>NIBBLX FaultPlane Enterprise v4.1.0 — Own Every Bit</title>
<link rel="icon" type="image/png" href="/favicon.ico">
<style>
:root{
  --bg:#060b16;--surface:#0c1426;--surface2:#111d36;--border:#1d2e4f;--border-hi:#2a4270;
  --text:#e6edf7;--muted:#8da2c0;--dim:#647999;
  --cyan:#38bdf8;--emerald:#34d399;--amber:#fbbf24;--rose:#fb7185;--violet:#a78bfa;--blue:#60a5fa;
  --mono:ui-monospace,SFMono-Regular,Menlo,Monaco,Consolas,monospace;
  --sans:Inter,-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,Helvetica,Arial,sans-serif;
}
*{box-sizing:border-box}
html,body{margin:0;padding:0;background:var(--bg);color:var(--text);font-family:var(--sans);font-size:14px;line-height:1.45;-webkit-font-smoothing:antialiased}
.wrap{max-width:1460px;margin:0 auto;padding:18px 22px 36px}

/* Top Brand & Telemetry Header */
.topbar{
  display:flex;flex-direction:column;gap:12px;
  padding:16px 20px;margin-bottom:16px;
  background:linear-gradient(145deg,#0d182f 0%,#091121 100%);
  border:1px solid var(--border);border-radius:14px;
  box-shadow:0 8px 28px rgba(0,0,0,.35);
}
.topbar-row{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:14px}
.brand-lockup{display:flex;align-items:center;gap:16px;min-width:0}
.nibblx-logo{height:40px;width:auto;display:block;flex-shrink:0;filter:drop-shadow(0 2px 8px rgba(56,189,248,.16))}
.brand-divider{width:1px;height:36px;background:var(--border-hi);flex-shrink:0}
.product-meta{display:flex;flex-direction:column;gap:3px;min-width:0}
.product-title-row{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.product-title{margin:0;font-size:17px;font-weight:700;letter-spacing:-.015em;color:#f8fafc}
.ver-tag{font-family:var(--mono);font-size:11px;font-weight:700;padding:2px 7px;border-radius:6px;background:rgba(56,189,248,.14);color:var(--cyan);border:1px solid rgba(56,189,248,.35)}
.sys-sub{font-family:var(--mono);font-size:11.5px;color:var(--muted);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}

.pills{display:flex;flex-wrap:wrap;gap:8px;align-items:center}
.pill{
  font-size:12px;font-weight:600;padding:5px 11px;border-radius:999px;
  border:1px solid var(--border);background:var(--surface2);color:var(--text);
  display:inline-flex;align-items:center;gap:7px;white-space:nowrap;
}
.pill.ok{border-color:#065f46;background:rgba(6,95,70,.28);color:var(--emerald)}
.pill.warn{border-color:#78350f;background:rgba(120,53,15,.30);color:var(--amber)}
.pill.err{border-color:#881337;background:rgba(136,19,55,.32);color:var(--rose)}
.dot{width:7px;height:7px;border-radius:50%;background:currentColor;display:inline-block}

.toolbar{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:10px;padding-top:10px;border-top:1px solid rgba(29,46,79,.75)}
.toolbar-group{display:flex;flex-wrap:wrap;align-items:center;gap:8px}
.ctrl-label{font-size:11px;text-transform:uppercase;letter-spacing:.06em;color:var(--dim);font-weight:600}

/* Uniform Inputs & Buttons */
select,input,button{
  font-family:var(--sans);font-size:12.5px;height:34px;border-radius:8px;
  border:1px solid var(--border);background:#081020;color:var(--text);
  padding:0 10px;transition:border-color .15s,background .15s,opacity .15s;
}
input[type="number"],input[type="password"],.mono{font-family:var(--mono);font-variant-numeric:tabular-nums}
select{cursor:pointer;padding-right:24px}
input:focus,select:focus{outline:none;border-color:var(--cyan);box-shadow:0 0 0 2px rgba(56,189,248,.16)}
button{
  cursor:pointer;background:#142341;font-weight:600;height:36px;padding:0 14px;
  display:inline-flex;align-items:center;justify-content:center;gap:7px;white-space:nowrap;
}
button:hover{background:#1b3058;border-color:var(--cyan)}
button:disabled{opacity:.55;cursor:not-allowed}
button.sm{height:34px;padding:0 12px}
button.primary{background:linear-gradient(135deg,#0284c7,#0369a1);border-color:#38bdf8;color:#fff}
button.primary:hover{background:linear-gradient(135deg,#0ea5e9,#0284c7)}
button.emerald{background:#065f46;border-color:#34d399;color:#ecfdf5}
button.emerald:hover{background:#047857}
button.amber{background:#78350f;border-color:#fbbf24;color:#fffbeb}
button.amber:hover{background:#92400e}
button.danger{background:rgba(127,29,29,.75);border-color:#fb7185;color:#fff1f2;height:28px;padding:0 10px;font-size:11.5px}
button.danger:hover{background:#991b1b}

/* Alerts */
.alerts{display:flex;flex-direction:column;gap:8px;margin-bottom:14px}
.alert{padding:10px 14px;border-radius:10px;font-size:13px;border:1px solid #78350f;background:#261607;color:var(--amber);display:flex;justify-content:space-between;align-items:center;gap:12px}
.alert.crit{border-color:#9f1239;background:#2b0a14;color:var(--rose)}

/* KPI Row */
.kpi-grid{display:grid;grid-template-columns:repeat(6,minmax(0,1fr));gap:12px;margin-bottom:16px}
@media(max-width:1280px){.kpi-grid{grid-template-columns:repeat(3,minmax(0,1fr))}}
@media(max-width:720px){.kpi-grid{grid-template-columns:repeat(2,minmax(0,1fr))}}
.card{
  background:var(--surface);border:1px solid var(--border);border-radius:12px;padding:15px 16px;
  display:flex;flex-direction:column;min-width:0;
}
.k-label{font-size:11px;font-weight:700;text-transform:uppercase;letter-spacing:.06em;color:var(--muted)}
.k-val{font-family:var(--mono);font-variant-numeric:tabular-nums;font-size:22px;font-weight:700;margin-top:6px;color:#f8fafc;letter-spacing:-.02em}
.k-sub{font-size:11.5px;color:var(--muted);margin-top:5px;line-height:1.35}


/* v4.1.0 NIBBLX Sovereign Fabric Strip */
.fabric-grid{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:12px;margin-bottom:16px}
@media(max-width:1120px){.fabric-grid{grid-template-columns:repeat(2,minmax(0,1fr))}}
@media(max-width:640px){.fabric-grid{grid-template-columns:1fr}}
.fabric-card{background:linear-gradient(155deg,#0d1a33 0%,#0a1326 100%);border:1px solid #243b67;border-radius:12px;padding:13px 15px;display:flex;flex-direction:column;min-width:0}
.fabric-tag{font-family:var(--mono);font-size:10.5px;font-weight:700;color:var(--cyan);letter-spacing:.05em;text-transform:uppercase}
.fabric-val{font-family:var(--mono);font-variant-numeric:tabular-nums;font-size:18px;font-weight:700;color:#f8fafc;margin-top:5px}
.audit-hash{font-family:var(--mono);font-size:10.5px;color:var(--violet);background:rgba(167,139,250,.12);padding:1px 5px;border-radius:4px;margin-left:5px}

/* Charts 2x2 Grid */
.charts-grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px;margin-bottom:16px}
@media(max-width:980px){.charts-grid{grid-template-columns:1fr}}
.chart-head{display:flex;justify-content:space-between;align-items:center;margin-bottom:10px;gap:10px;flex-wrap:wrap}
.chart-title{font-size:14px;font-weight:700;color:#f1f5f9;letter-spacing:-.01em}
.legend{display:flex;flex-wrap:wrap;gap:12px;font-size:11.5px;color:var(--muted)}
.leg-item{display:inline-flex;align-items:center;gap:5px}
.swatch{width:10px;height:10px;border-radius:3px;display:inline-block}
canvas{width:100%;height:212px;display:block;border-radius:9px;background:#070e1d;border:1px solid rgba(29,46,79,.6)}

.gauge-row{margin-top:10px;display:flex;justify-content:space-between;align-items:center;font-size:12px;color:var(--muted)}
.gauge-bar{height:10px;background:#070e1d;border:1px solid var(--border);border-radius:999px;overflow:hidden;margin-top:6px}
.gauge-fill{height:100%;background:linear-gradient(90deg,var(--emerald),var(--cyan));transition:width .25s ease}

/* 3-Column Operations Row with Baseline-Aligned Actions */
.ops-grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:14px;margin-bottom:16px}
@media(max-width:1120px){.ops-grid{grid-template-columns:1fr}}
.ops-card{justify-content:space-between;gap:14px}
.ops-body{display:flex;flex-direction:column;gap:10px}
.form-grid-2{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px}
.form-grid-3{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px}
.field{display:flex;flex-direction:column;gap:5px;min-width:0}
.field label{font-size:11px;font-weight:600;color:var(--muted);letter-spacing:.02em}
.field input,.field select{width:100%}
.btn-row{display:flex;flex-wrap:wrap;gap:8px;align-items:center;padding-top:4px;border-top:1px solid rgba(29,46,79,.55)}

/* Bottom Fleet Table + Audit Log */
.split-bottom{display:grid;grid-template-columns:1.55fr 1fr;gap:14px;margin-bottom:18px}
@media(max-width:1120px){.split-bottom{grid-template-columns:1fr}}
.table-wrap{overflow-x:auto;border:1px solid var(--border);border-radius:9px}
table{width:100%;border-collapse:collapse;font-size:12.5px}
th,td{padding:10px 12px;border-bottom:1px solid rgba(29,46,79,.75);text-align:left;white-space:nowrap}
tr:last-child td{border-bottom:none}
th{font-size:11px;font-weight:700;text-transform:uppercase;letter-spacing:.05em;color:var(--cyan);background:#0f1b33}
td.num{font-family:var(--mono);font-variant-numeric:tabular-nums}
tr:hover td{background:rgba(17,29,54,.75)}
.badge{padding:3px 9px;border-radius:999px;font-size:11px;font-weight:700;display:inline-block}
.badge.ok{background:rgba(6,95,70,.32);color:var(--emerald);border:1px solid #065f46}
.badge.warn{background:rgba(120,53,15,.32);color:var(--amber);border:1px solid #78350f}
.badge.bpf{background:rgba(3,105,161,.28);color:var(--cyan);border:1px solid #0284c7}

.audit-list{max-height:290px;overflow-y:auto;display:flex;flex-direction:column;gap:7px;margin-top:4px}
.audit-item{font-size:12px;padding:9px 11px;border-radius:8px;background:#081020;border:1px solid var(--border);display:flex;justify-content:space-between;align-items:flex-start;gap:10px}
.audit-tag{font-family:var(--mono);font-weight:700;font-size:11px;color:var(--cyan);margin-right:4px}
.audit-tag.WARN{color:var(--amber)}
.audit-tag.ACTION{color:var(--emerald)}
.audit-ts{font-family:var(--mono);font-size:11px;color:var(--dim);white-space:nowrap}

.links{display:flex;flex-wrap:wrap;gap:14px;font-size:12px;margin-top:12px;padding-top:10px;border-top:1px solid rgba(29,46,79,.55)}
.links a{color:var(--cyan);text-decoration:none;font-weight:600}
.links a:hover{text-decoration:underline}

/* Brand Footer */
.footer{
  display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:10px;
  padding:12px 16px;border-top:1px solid var(--border);font-size:12px;color:var(--dim);
}
.footer strong{color:var(--text);letter-spacing:.03em}

.toast{
  position:fixed;right:20px;bottom:20px;background:#0f1d38;border:1px solid var(--cyan);
  color:#f8fafc;padding:11px 16px;border-radius:10px;font-size:13px;font-weight:600;
  box-shadow:0 12px 32px rgba(0,0,0,.5);display:none;z-index:60;
}
</style>
</head>
<body>
<div class="wrap">
  <header class="topbar">
    <div class="topbar-row">
      <div class="brand-lockup">
        <img src="/assets/nibblx-logo.png" alt="NIBBLX — OWN EVERY BIT." class="nibblx-logo">
        <div class="brand-divider"></div>
        <div class="product-meta">
          <div class="product-title-row">
            <h1 class="product-title">FaultPlane Enterprise · Sovereign Fabric</h1>
            <span class="ver-tag">v4.1.0</span>
          </div>
          <div class="sys-sub" id="sys-subtitle">Connecting to faultplaned control plane...</div>
        </div>
      </div>
      <div class="pills">
        <span class="pill" id="pill-mode"><span class="dot"></span>Mode</span>
        <span class="pill" id="pill-io"><span class="dot"></span>I/O</span>
        <span class="pill" id="pill-ap"><span class="dot"></span>Autopilot</span>
        <span class="pill ok" id="pill-siv"><span class="dot"></span>NIBBLX-512 SIV</span>
        <span class="pill ok" id="pill-dedup"><span class="dot"></span>0xNB-KV Dedup</span>
        <span class="pill ok" id="pill-bb"><span class="dot"></span>BlackBox Verified</span>
      </div>
    </div>

    <div class="toolbar">
      <div class="toolbar-group">
        <span class="ctrl-label">Display</span>
        <select id="sel-currency" title="Currency">
          <option value="USD">USD ($)</option>
          <option value="INR">INR (₹)</option>
        </select>
        <select id="sel-poll" title="Refresh Interval">
          <option value="1000">Live 1s</option>
          <option value="2000" selected>Live 2s</option>
          <option value="5000">Live 5s</option>
          <option value="0">Paused</option>
        </select>
      </div>
      <div class="toolbar-group">
        <span class="ctrl-label">Auth Token</span>
        <input id="inp-token" type="password" value="" placeholder="Bearer Token" style="width:175px" title="API Bearer Token">
        <button class="sm" onclick="fetchState()">Refresh</button>
      </div>
    </div>
  </header>

  <div id="alerts-box" class="alerts"></div>

  <section class="kpi-grid">
    <div class="card">
      <div class="k-label">Fleet Health</div>
      <div class="k-val" id="kpi-nodes">--</div>
      <div class="k-sub" id="kpi-nodes-sub">--</div>
    </div>
    <div class="card">
      <div class="k-label">DRAM Saved &amp; Ratio</div>
      <div class="k-val" id="kpi-dram">--</div>
      <div class="k-sub" id="kpi-dram-sub">--</div>
    </div>
    <div class="card">
      <div class="k-label">Est. Monthly Savings</div>
      <div class="k-val" id="kpi-save">--</div>
      <div class="k-sub" id="kpi-save-sub">--</div>
    </div>
    <div class="card">
      <div class="k-label">Fault Latency (p99)</div>
      <div class="k-val" id="kpi-p99">--</div>
      <div class="k-sub" id="kpi-p99-sub">--</div>
    </div>
    <div class="card">
      <div class="k-label">Linux cgroup v2 PSI</div>
      <div class="k-val" id="kpi-psi">--</div>
      <div class="k-sub" id="kpi-psi-sub">--</div>
    </div>
    <div class="card">
      <div class="k-label">Compaction &amp; LRU</div>
      <div class="k-val" id="kpi-comp">--</div>
      <div class="k-sub" id="kpi-comp-sub">--</div>
    </div>
  </section>


  <section class="fabric-grid">
    <div class="fabric-card">
      <div class="fabric-tag">0xNB-KV · Tenant-Isolated Dedup</div>
      <div class="fabric-val" id="fab-dedup">0 hits</div>
      <div class="k-sub" id="fab-dedup-sub">0 B saved · 0 cross-tenant isolated</div>
    </div>
    <div class="fabric-card">
      <div class="fabric-tag">Tier-1 L1 ZPool · REAP Prefetch</div>
      <div class="fabric-val" id="fab-ghost">0 ZPool hits</div>
      <div class="k-sub" id="fab-ghost-sub">0p (0 B) · 0 REAP · 0 L2 spills</div>
    </div>
    <div class="fabric-card">
      <div class="fabric-tag">NIBBLX-512 · 2-Pass SIV Cold AEAD</div>
      <div class="fabric-val" id="fab-siv">0 sealed</div>
      <div class="k-sub" id="fab-siv-sub">0 auth verified · 0 tamper blocked</div>
    </div>
    <div class="fabric-card">
      <div class="fabric-tag">NIBBLX BlackBox &amp; 1024 Anti-Replay</div>
      <div class="fabric-val" id="fab-bb">VERIFIED</div>
      <div class="k-sub mono" id="fab-bb-sub">root: --</div>
    </div>
  </section>

  <section class="charts-grid">
    <div class="card">
      <div class="chart-head">
        <div class="chart-title">Page Fault Latency Percentiles (µs) vs SLO</div>
        <div class="legend">
          <span class="leg-item"><span class="swatch" style="background:var(--cyan)"></span>p50</span>
          <span class="leg-item"><span class="swatch" style="background:var(--amber)"></span>p99</span>
          <span class="leg-item"><span class="swatch" style="background:var(--rose)"></span>SLO Target</span>
        </div>
      </div>
      <canvas id="chart-latency"></canvas>
    </div>

    <div class="card">
      <div class="chart-head">
        <div class="chart-title">Linux Memory Pressure PSI (%) &amp; Throttle Line</div>
        <div class="legend">
          <span class="leg-item"><span class="swatch" style="background:var(--violet)"></span>some avg10</span>
          <span class="leg-item"><span class="swatch" style="background:var(--rose)"></span>full avg10</span>
          <span class="leg-item"><span class="swatch" style="background:var(--amber)"></span>Max PSI</span>
        </div>
      </div>
      <canvas id="chart-psi"></canvas>
    </div>

    <div class="card">
      <div class="chart-head">
        <div class="chart-title">DRAM Compression &amp; Zero-Page Dedup Breakdown</div>
        <div class="legend">
          <span class="leg-item"><span class="swatch" style="background:var(--emerald)"></span>Zero-Skipped</span>
          <span class="leg-item"><span class="swatch" style="background:var(--blue)"></span>Hybrid LZ/RLE</span>
          <span class="leg-item"><span class="swatch" style="background:var(--violet)"></span>Cross-VM Dedup</span>
          <span class="leg-item"><span class="swatch" style="background:var(--amber)"></span>Cold Written</span>
        </div>
      </div>
      <canvas id="chart-memory"></canvas>
      <div class="gauge-row">
        <span>Lock-Free Ring Buffer Occupancy (Backpressure @ 80%)</span>
        <strong id="ring-pct" class="mono" style="color:var(--cyan)">0%</strong>
      </div>
      <div class="gauge-bar"><div class="gauge-fill" id="ring-fill" style="width:0%"></div></div>
    </div>

    <div class="card">
      <div class="chart-head">
        <div class="chart-title">Fleet Nodes — DRAM Saved (MB) by Node</div>
        <div class="legend">
          <span class="leg-item"><span class="swatch" style="background:var(--cyan)"></span>bpf_fault</span>
          <span class="leg-item"><span class="swatch" style="background:var(--violet)"></span>uffd Fallback</span>
          <span class="leg-item"><span class="swatch" style="background:var(--rose)"></span>Throttled</span>
        </div>
      </div>
      <canvas id="chart-fleet"></canvas>
    </div>
  </section>

  <section class="ops-grid">
    <div class="card ops-card">
      <div class="ops-body">
        <div>
          <div class="chart-title">Live C++20 Engine-IO Controls</div>
          <div class="k-sub">Execute real snapshot drains, cold-tier evictions &amp; online compaction</div>
        </div>
        <div class="form-grid-2">
          <div class="field">
            <label for="inp-vm-id">VM ID</label>
            <input id="inp-vm-id" type="number" value="101" min="1">
          </div>
          <div class="field">
            <label for="sel-vm-mb">Snapshot Size</label>
            <select id="sel-vm-mb">
              <option value="4">4 MB (1,024 pages)</option>
              <option value="8" selected>8 MB (2,048 pages)</option>
              <option value="16">16 MB (4,096 pages)</option>
              <option value="32">32 MB (8,192 pages)</option>
            </select>
          </div>
        </div>
      </div>
      <div class="btn-row">
        <button class="primary" onclick="triggerSnapshot(this)">Run Snapshot Burst</button>
        <button class="amber" onclick="triggerEvict(this)">Evict 64 Pages</button>
        <button class="emerald" onclick="triggerCompact(this)">Online Compaction</button>
        <button class="primary" onclick="triggerDedupBurst(this)">Tenant Dedup Burst</button>
        <button class="emerald" onclick="triggerReapPrefetch(this)">REAP Batch Prefetch</button>
        <button class="amber" onclick="triggerCheckpoint(this)">SIV Checkpoint</button>
      </div>
    </div>

    <div class="card ops-card">
      <div class="ops-body">
        <div>
          <div class="chart-title">Autopilot SLO &amp; PSI Policy Tuner</div>
          <div class="k-sub">Closed-loop eviction aggressiveness &amp; tail-latency guardrails</div>
        </div>
        <div class="form-grid-2">
          <div class="field">
            <label for="inp-slo-p99">Target p99 SLO (µs)</label>
            <input id="inp-slo-p99" type="number" step="0.5" min="1" max="100" value="10.0">
          </div>
          <div class="field">
            <label for="inp-slo-psi">Max PSI Full (%)</label>
            <input id="inp-slo-psi" type="number" step="0.5" min="1" max="80" value="10.0">
          </div>
        </div>
        <div class="field">
          <label for="sel-policy">Policy Mode</label>
          <select id="sel-policy">
            <option value="Auto">Auto (Closed-Loop PSI + SLO)</option>
            <option value="Conservative">Conservative (2-Page Prefetch)</option>
            <option value="Balanced">Balanced (4-Page Prefetch)</option>
            <option value="Aggressive">Aggressive (8-Page Prefetch)</option>
          </select>
        </div>
      </div>
      <div class="btn-row">
        <button class="primary" onclick="applySlo(this)">Apply Policy</button>
      </div>
    </div>

    <div class="card ops-card">
      <div class="ops-body">
        <div>
          <div class="chart-title">Register / Simulate Fleet Node</div>
          <div class="k-sub">Inject a bare-metal node heartbeat via Bearer-auth REST API</div>
        </div>
        <div class="form-grid-2">
          <div class="field">
            <label for="inp-node-id">Node ID</label>
            <input id="inp-node-id" type="text" value="bm-blr-02">
          </div>
          <div class="field">
            <label for="inp-node-dram">DRAM Saved (MB)</label>
            <input id="inp-node-dram" type="number" value="4096" min="1">
          </div>
        </div>
        <div class="form-grid-3">
          <div class="field">
            <label for="inp-node-psi">PSI Full (%)</label>
            <input id="inp-node-psi" type="number" step="0.1" value="0.6">
          </div>
          <div class="field">
            <label for="inp-node-p99">p99 (µs)</label>
            <input id="inp-node-p99" type="number" step="0.1" value="1.7">
          </div>
          <div class="field">
            <label for="sel-node-bpf">Runtime</label>
            <select id="sel-node-bpf">
              <option value="true">bpf_fault</option>
              <option value="false">uffd fallback</option>
            </select>
          </div>
        </div>
      </div>
      <div class="btn-row">
        <button class="emerald" onclick="addFleetNode(this)">Send Heartbeat</button>
      </div>
    </div>
  </section>

  <section class="split-bottom">
    <div class="card">
      <div class="chart-head">
        <div class="chart-title">Managed Bare-Metal Fleet</div>
        <input id="inp-filter" type="text" placeholder="Filter node..." oninput="renderTable()" style="width:180px">
      </div>
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Node ID</th><th>Runtime Mode</th><th>I/O</th><th>DRAM Saved</th><th>PSI Full</th><th>p99 Fault</th><th>Status</th><th>Action</th>
            </tr>
          </thead>
          <tbody id="fleet-tbody"></tbody>
        </table>
      </div>
      <div class="links">
        <a href="/metrics" target="_blank">Prometheus /metrics</a>
        <a href="/healthz" target="_blank">Health /healthz</a>
        <a href="#" onclick="exportAudit();return false">Export Audit Log (NDJSON)</a>
      </div>
    </div>

    <div class="card">
      <div class="chart-head">
        <div class="chart-title">NIBBLX BlackBox Tamper-Evident Audit</div>
        <div style="display:flex;align-items:center;gap:8px"><span class="k-sub mono" id="audit-count">0 events</span><button class="sm" onclick="verifyBlackBox(this)">Verify Chain</button></div>
      </div>
      <div class="audit-list" id="audit-list"></div>
    </div>
  </section>

  <footer class="footer">
    <div><strong>NIBBLX</strong> — OWN EVERY BIT. &nbsp;·&nbsp; FaultPlane Enterprise v4.1.0</div>
    <div>Open-Core Architecture: GPL-2.0 eBPF &nbsp;·&nbsp; Apache 2.0 Core &nbsp;·&nbsp; Commercial Fleet Console</div>
  </footer>
</div>

<div class="toast" id="toast"></div>

<script>
let lastState = null;
let pollTimer = null;
let sloSynced = false;


function escHtml(v){
  return String(v == null ? '' : v)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function showToast(msg){
  const t = document.getElementById('toast');
  t.textContent = msg;
  t.style.display = 'block';
  clearTimeout(t._tm);
  t._tm = setTimeout(() => { t.style.display = 'none'; }, 2800);
}

const tokInput = document.getElementById('inp-token');
if(tokInput){
  const savedTok = sessionStorage.getItem('fp_api_token');
  if(savedTok) tokInput.value = savedTok;
  tokInput.addEventListener('change', () => sessionStorage.setItem('fp_api_token', tokInput.value.trim()));
}

function authHeaders(){
  const tok = document.getElementById('inp-token').value.trim();
  return {'Content-Type':'application/json','Authorization':'Bearer ' + tok};
}

function fmtBytes(b){
  if(b >= 1073741824) return (b/1073741824).toFixed(2) + ' GB';
  if(b >= 1048576) return (b/1048576).toFixed(2) + ' MB';
  if(b >= 1024) return (b/1024).toFixed(1) + ' KB';
  return b + ' B';
}

async function fetchState(){
  try{
    const res = await fetch('/api/v1/state');
    if(!res.ok) throw new Error('HTTP ' + res.status);
    lastState = await res.json();
    renderAll(lastState);
  }catch(e){
    document.getElementById('sys-subtitle').textContent = 'Disconnected: ' + e.message;
  }
}

async function postControl(path, payload, label, btn){
  if(btn) btn.disabled = true;
  try{
    const res = await fetch(path, {method:'POST', headers:authHeaders(), body:JSON.stringify(payload)});
    const data = await res.json();
    if(!res.ok) throw new Error(data.error || ('HTTP ' + res.status));
    showToast(label + ' OK');
    await fetchState();
  }catch(e){
    showToast('Error: ' + e.message);
  }finally{
    if(btn) btn.disabled = false;
  }
}

function triggerSnapshot(btn){
  const vm_id = parseInt(document.getElementById('inp-vm-id').value, 10) || 101;
  const vm_mb = parseInt(document.getElementById('sel-vm-mb').value, 10) || 8;
  postControl('/api/v1/control/snapshot', {vm_id, vm_mb}, 'Snapshot ' + vm_mb + ' MB', btn);
}

function triggerEvict(btn){
  postControl('/api/v1/control/evict', {count: 64}, 'Cold Eviction (64 pages)', btn);
}


function triggerDedupBurst(btn){
  postControl('/api/v1/control/dedup-burst', {vms: 4, pages: 64}, 'Tenant-Isolated Dedup Burst', btn);
}
function triggerReapPrefetch(btn){
  postControl('/api/v1/control/reap-prefetch', {vm_id: 500, pages: 64}, 'REAP Batch Working-Set Prefetch', btn);
}
function triggerCheckpoint(btn){
  postControl('/api/v1/control/checkpoint', {}, 'SIV Manifest Checkpoint Saved', btn);
}

async function verifyBlackBox(btn){
  if(btn) btn.disabled = true;
  try{
    const res = await fetch('/api/v1/audit/verify');
    const d = await res.json();
    showToast(d.verified ? ('BlackBox Chain VERIFIED (' + d.total_events + ' events)') : 'ALERT: BlackBox Chain TAMPERED!');
    await fetchState();
  }catch(e){
    showToast('Verify failed: ' + e.message);
  }finally{
    if(btn) btn.disabled = false;
  }
}

function triggerCompact(btn){
  postControl('/api/v1/control/compact', {}, 'Online Compaction', btn);
}

function applySlo(btn){
  const target_p99_us = parseFloat(document.getElementById('inp-slo-p99').value) || 10.0;
  const max_psi_full_avg10 = parseFloat(document.getElementById('inp-slo-psi').value) || 10.0;
  const override_mode = document.getElementById('sel-policy').value;
  postControl('/api/v1/control/slo', {target_p99_us, max_psi_full_avg10, override_mode}, 'SLO Policy Updated', btn);
}

function addFleetNode(btn){
  const node_id = document.getElementById('inp-node-id').value.trim();
  if(!node_id){ showToast('Enter Node ID'); return; }
  const payload = {
    node_id,
    dram_saved_mb: parseFloat(document.getElementById('inp-node-dram').value) || 1024,
    psi_full_avg10: parseFloat(document.getElementById('inp-node-psi').value) || 0.5,
    p99_fault_us: parseFloat(document.getElementById('inp-node-p99').value) || 1.8,
    bpf_fault: document.getElementById('sel-node-bpf').value === 'true',
    io_uring_active: true
  };
  postControl('/api/v1/nodes/heartbeat', payload, 'Node ' + node_id + ' Registered', btn);
}

async function removeNode(nodeId){
  try{
    const res = await fetch('/api/v1/nodes/' + encodeURIComponent(nodeId), {method:'DELETE', headers:authHeaders()});
    if(!res.ok) throw new Error('HTTP ' + res.status);
    showToast('Removed ' + nodeId);
    await fetchState();
  }catch(e){
    showToast('Remove failed: ' + e.message);
  }
}

async function exportAudit(){
  try{
    const res = await fetch('/api/v1/audit/export', {headers:authHeaders()});
    if(!res.ok) throw new Error('Unauthorized or HTTP ' + res.status);
    const txt = await res.text();
    const blob = new Blob([txt], {type:'application/x-ndjson'});
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url; a.download = 'nibblx-faultplane-audit.ndjson'; a.click();
    URL.revokeObjectURL(url);
    showToast('Audit NDJSON downloaded');
  }catch(e){
    showToast('Export failed: ' + e.message);
  }
}

function renderAll(s){
  const cur = document.getElementById('sel-currency').value;
  document.getElementById('sys-subtitle').textContent =
    'Kernel ' + s.kernel_release + ' · BTF ' + s.has_btf + ' · uffd ' + (s.stats.uffd_syscall_available ? 'ready' : 'restricted');

  const pm = document.getElementById('pill-mode');
  pm.className = 'pill ' + (s.mode === 'BpfFaultNative' ? 'ok' : 'warn');
  pm.innerHTML = '<span class="dot"></span>' + (s.mode === 'BpfFaultNative' ? 'bpf_fault Native' : 'uffd Safe Fallback');

  const pio = document.getElementById('pill-io');
  pio.className = 'pill ' + (s.stats.io_uring_active ? 'ok' : 'warn');
  pio.innerHTML = '<span class="dot"></span>' + (s.stats.io_uring_active ? 'io_uring Active' : 'POSIX Fallback');

  const pap = document.getElementById('pill-ap');
  pap.className = 'pill ' + (s.decision.psi_throttled ? 'err' : 'ok');
  pap.innerHTML = '<span class="dot"></span>Autopilot: ' + s.decision.aggressiveness;


  const psiv = document.getElementById('pill-siv');
  psiv.className = 'pill ' + (s.stats.crypto_auth_failures > 0 ? 'err' : (s.stats.encryption_active ? 'ok' : 'warn'));
  psiv.innerHTML = '<span class="dot"></span>' + (s.stats.crypto_auth_failures > 0 ? ('SIV TAMPER (' + s.stats.crypto_auth_failures + ')') : 'NIBBLX-512 SIV');

  const pded = document.getElementById('pill-dedup');
  pded.className = 'pill ' + (s.stats.dedup_active ? 'ok' : 'warn');
  pded.innerHTML = '<span class="dot"></span>0xNB-KV Dedup: ' + s.stats.dedup_hits;

  const pbb = document.getElementById('pill-bb');
  const bbOk = s.blackbox && s.blackbox.verified;
  pbb.className = 'pill ' + (bbOk ? 'ok' : 'err');
  pbb.innerHTML = '<span class="dot"></span>' + (bbOk ? 'BlackBox Verified' : 'BlackBox TAMPERED');

  document.getElementById('fab-dedup').textContent = s.stats.dedup_hits + ' hits';
  document.getElementById('fab-dedup-sub').textContent = fmtBytes(s.stats.dedup_bytes_saved || 0) + ' saved · ' + (s.stats.tenant_isolation_blocks || 0) + ' cross-tenant isolated';
  document.getElementById('fab-ghost').textContent = (s.stats.zpool_hits || 0) + ' ZPool hits';
  document.getElementById('fab-ghost-sub').textContent = (s.stats.zpool_pages_resident || 0) + 'p (' + fmtBytes(s.stats.zpool_bytes_used || 0) + ') · ' + (s.stats.reap_prefetched_pages || 0) + ' REAP · ' + (s.stats.l2_nvme_spills || 0) + ' L2 spills';
  document.getElementById('fab-siv').textContent = s.stats.encrypted_pages_written + ' sealed';
  document.getElementById('fab-siv-sub').textContent = s.stats.crypto_auth_verified + ' auth OK · ' + s.stats.crypto_auth_failures + ' tamper blocked';
  document.getElementById('fab-bb').textContent = bbOk ? 'CHAIN INTACT' : 'TAMPER ALERT';
  const rb = s.crypto ? s.crypto.replays_blocked : 0;
  const ks = s.crypto ? s.crypto.key_source : 'csprng';
  document.getElementById('fab-bb-sub').textContent = 'root: ' + (s.blackbox ? s.blackbox.root_hash.slice(0, 14) : '--') + '… · key: ' + ks + ' · replays: ' + rb;

  if(!sloSynced){
    document.getElementById('inp-slo-p99').value = s.slo.target_p99_us.toFixed(1);
    document.getElementById('inp-slo-psi').value = s.slo.max_psi_full_avg10.toFixed(1);
    document.getElementById('sel-policy').value = s.slo.override_mode;
    sloSynced = true;
  }

  const ab = document.getElementById('alerts-box');
  ab.innerHTML = '';
  (s.alerts || []).forEach(a => {
    const div = document.createElement('div');
    div.className = 'alert' + (a.severity === 'CRITICAL' ? ' crit' : '');
    div.innerHTML = '<span><strong>[' + escHtml(a.severity) + ']</strong> ' + escHtml(a.message) + '</span><span>Action: ' + escHtml(a.remediation) + '</span>';
    ab.appendChild(div);
  });

  document.getElementById('kpi-nodes').textContent = s.fleet.summary.healthy_nodes + ' / ' + s.fleet.summary.total_nodes + ' healthy';
  document.getElementById('kpi-nodes-sub').textContent = s.fleet.summary.bpf_fault_nodes + ' bpf_fault native nodes';

  document.getElementById('kpi-dram').textContent = s.fleet.summary.total_dram_saved_gb.toFixed(2) + ' GB';
  document.getElementById('kpi-dram-sub').textContent = s.compression_ratio.toFixed(2) + 'x ratio · ' + s.stats.pages_zero_skipped + ' zero-pages skipped';

  if(cur === 'INR'){
    document.getElementById('kpi-save').textContent = '₹' + Math.round(s.fleet.summary.est_monthly_savings_inr).toLocaleString('en-IN') + '/mo';
  }else{
    document.getElementById('kpi-save').textContent = '$' + Math.round(s.fleet.summary.est_monthly_savings_usd).toLocaleString('en-US') + '/mo';
  }
  document.getElementById('kpi-save-sub').textContent = '100-node model: $' + Math.round(s.decision.est_100node_usd_mo).toLocaleString('en-US') + '/mo';

  const latest = s.history.length ? s.history[s.history.length - 1] : {p99_us: 1.8, p50_us: 1.2};
  document.getElementById('kpi-p99').textContent = latest.p99_us.toFixed(2) + ' µs';
  document.getElementById('kpi-p99-sub').textContent = 'SLO ≤ ' + s.slo.target_p99_us.toFixed(1) + ' µs · Prefetch ' + s.decision.prefetch_pages + 'p';

  document.getElementById('kpi-psi').textContent = s.psi.full_avg10.toFixed(2) + '%';
  document.getElementById('kpi-psi-sub').textContent = 'some ' + s.psi.some_avg10.toFixed(2) + '% · cap ' + s.slo.max_psi_full_avg10.toFixed(1) + '%';

  document.getElementById('kpi-comp').textContent = fmtBytes(s.stats.compaction_bytes_reclaimed);
  document.getElementById('kpi-comp-sub').textContent = s.stats.compaction_runs + ' runs · ' + s.stats.pages_lru_auto_evicted + ' LRU evicted';

  document.getElementById('ring-pct').textContent = s.stats.ring_occupancy_pct + '%';
  document.getElementById('ring-fill').style.width = Math.min(100, s.stats.ring_occupancy_pct) + '%';

  renderTable();
  renderAudit(s.audit || []);
  drawLatencyChart(s.history, s.slo.target_p99_us);
  drawPsiChart(s.history, s.slo.max_psi_full_avg10);
  drawMemoryChart(s.stats);
  drawFleetChart(s.fleet.nodes);
}

function renderTable(){
  if(!lastState) return;
  const q = document.getElementById('inp-filter').value.trim().toLowerCase();
  const tb = document.getElementById('fleet-tbody');
  tb.innerHTML = '';
  lastState.fleet.nodes.filter(n => n.node_id.toLowerCase().includes(q)).forEach(n => {
    const tr = document.createElement('tr');
    const modeBadge = n.mode === 'BpfFaultNative'
      ? '<span class="badge bpf">bpf_fault</span>'
      : '<span class="badge warn">uffd fallback</span>';
    const stBadge = n.healthy
      ? '<span class="badge ok">HEALTHY</span>'
      : '<span class="badge warn">THROTTLED</span>';
    tr.innerHTML =
      '<td><strong class="mono">' + escHtml(n.node_id) + '</strong></td>' +
      '<td>' + modeBadge + '</td>' +
      '<td class="num">' + (n.io_uring_active ? 'io_uring' : 'POSIX') + '</td>' +
      '<td class="num">' + Number(n.dram_saved_mb).toFixed(1) + ' MB</td>' +
      '<td class="num">' + Number(n.psi_full_avg10).toFixed(2) + '%</td>' +
      '<td class="num">' + Number(n.p99_fault_us).toFixed(2) + ' µs</td>' +
      '<td>' + stBadge + '</td>' +
      '<td><button class="danger" data-remove-node="' + escHtml(n.node_id) + '">Remove</button></td>';
    const rmBtn = tr.querySelector('[data-remove-node]');
    if(rmBtn) rmBtn.addEventListener('click', () => removeNode(n.node_id));
    tb.appendChild(tr);
  });
}

function renderAudit(items){
  document.getElementById('audit-count').textContent = items.length + ' events';
  const box = document.getElementById('audit-list');
  box.innerHTML = '';
  items.slice().reverse().forEach(it => {
    const d = document.createElement('div');
    d.className = 'audit-item';
    const hTag = it.hash ? '<span class="audit-hash">#' + escHtml(it.seq) + ' ' + escHtml(it.hash) + '</span>' : '';
    d.innerHTML = '<div><span class="audit-tag ' + escHtml(it.severity) + '">[' + escHtml(it.severity) + ']</span> ' + escHtml(it.message) + hTag + '</div><div class="audit-ts">' + escHtml(it.ts_sec) + 's</div>';
    box.appendChild(d);
  });
}

function prepCanvas(id){
  const c = document.getElementById(id);
  const dpr = window.devicePixelRatio || 1;
  const w = c.clientWidth || 500;
  const h = c.clientHeight || 212;
  if(c.width !== Math.round(w*dpr) || c.height !== Math.round(h*dpr)){
    c.width = Math.round(w*dpr); c.height = Math.round(h*dpr);
  }
  const ctx = c.getContext('2d');
  ctx.setTransform(dpr,0,0,dpr,0,0);
  ctx.clearRect(0,0,w,h);
  return {ctx, w, h};
}

function drawGrid(ctx, w, h, pad, maxVal, unit){
  ctx.strokeStyle = '#172542'; ctx.lineWidth = 1;
  ctx.fillStyle = '#6e83a3'; ctx.font = '11px ui-monospace,monospace';
  ctx.textAlign = 'left';
  for(let i=0;i<=4;i++){
    const y = pad.t + (h - pad.t - pad.b) * (i/4);
    ctx.beginPath(); ctx.moveTo(pad.l, y); ctx.lineTo(w - pad.r, y); ctx.stroke();
    const val = maxVal * (1 - i/4);
    ctx.fillText(val.toFixed(1) + unit, 6, y + 4);
  }
}

function drawLine(ctx, pts, color, fillAlpha){
  if(!pts.length) return;
  ctx.strokeStyle = color; ctx.lineWidth = 2;
  ctx.beginPath();
  pts.forEach((p, i) => i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y));
  ctx.stroke();
  if(fillAlpha){
    ctx.lineTo(pts[pts.length-1].x, pts._baseY);
    ctx.lineTo(pts[0].x, pts._baseY);
    ctx.closePath();
    ctx.fillStyle = fillAlpha;
    ctx.fill();
  }
}

function drawLatencyChart(hist, slo){
  const {ctx, w, h} = prepCanvas('chart-latency');
  const pad = {l:52, r:16, t:16, b:24};
  let maxVal = Math.max(slo * 1.25, 5);
  hist.forEach(p => { if(p.p99_us > maxVal) maxVal = p.p99_us * 1.15; });
  drawGrid(ctx, w, h, pad, maxVal, 'µs');
  const cw = w - pad.l - pad.r, ch = h - pad.t - pad.b;

  const sy = pad.t + ch * (1 - slo / maxVal);
  ctx.save(); ctx.setLineDash([5,4]); ctx.strokeStyle = '#fb7185'; ctx.lineWidth = 1.5;
  ctx.beginPath(); ctx.moveTo(pad.l, sy); ctx.lineTo(w - pad.r, sy); ctx.stroke(); ctx.restore();

  if(hist.length < 2) return;
  const p50 = hist.map((d,i) => ({x: pad.l + cw*(i/(hist.length-1)), y: pad.t + ch*(1 - d.p50_us/maxVal)}));
  const p99 = hist.map((d,i) => ({x: pad.l + cw*(i/(hist.length-1)), y: pad.t + ch*(1 - d.p99_us/maxVal)}));
  p50._baseY = pad.t + ch; p99._baseY = pad.t + ch;
  drawLine(ctx, p99, '#fbbf24', 'rgba(251,191,36,0.10)');
  drawLine(ctx, p50, '#38bdf8', 'rgba(56,189,248,0.14)');
}

function drawPsiChart(hist, maxPsi){
  const {ctx, w, h} = prepCanvas('chart-psi');
  const pad = {l:52, r:16, t:16, b:24};
  let maxVal = Math.max(maxPsi * 1.4, 15);
  hist.forEach(p => { maxVal = Math.max(maxVal, p.psi_some_avg10 * 1.2, p.psi_full_avg10 * 1.2); });
  drawGrid(ctx, w, h, pad, maxVal, '%');
  const cw = w - pad.l - pad.r, ch = h - pad.t - pad.b;

  const ty = pad.t + ch * (1 - maxPsi / maxVal);
  ctx.save(); ctx.setLineDash([5,4]); ctx.strokeStyle = '#fbbf24'; ctx.lineWidth = 1.5;
  ctx.beginPath(); ctx.moveTo(pad.l, ty); ctx.lineTo(w - pad.r, ty); ctx.stroke(); ctx.restore();

  if(hist.length < 2) return;
  const some = hist.map((d,i) => ({x: pad.l + cw*(i/(hist.length-1)), y: pad.t + ch*(1 - d.psi_some_avg10/maxVal)}));
  const full = hist.map((d,i) => ({x: pad.l + cw*(i/(hist.length-1)), y: pad.t + ch*(1 - d.psi_full_avg10/maxVal)}));
  some._baseY = pad.t + ch; full._baseY = pad.t + ch;
  drawLine(ctx, some, '#a78bfa', 'rgba(167,139,250,0.14)');
  drawLine(ctx, full, '#fb7185', 'rgba(251,113,133,0.16)');
}

function drawMemoryChart(st){
  const {ctx, w, h} = prepCanvas('chart-memory');
  const zeroBytes = st.pages_zero_skipped * 4096;
  const compOut = st.compressed_bytes_out;
  const dedupBytes = st.dedup_bytes_saved || 0;
  const rawIn = Math.max(st.raw_bytes_in + dedupBytes, zeroBytes + compOut + dedupBytes, 1);
  const lzSaved = Math.max(0, rawIn - zeroBytes - compOut - dedupBytes);
  const segs = [
    {label:'Zero-Page Dedup', val:zeroBytes, color:'#34d399'},
    {label:'Hybrid LZ/RLE Saved', val:lzSaved, color:'#60a5fa'},
    {label:'0xNB-KV Cross-VM Dedup', val:dedupBytes, color:'#a78bfa'},
    {label:'SIV Cold Tier Written', val:compOut, color:'#fbbf24'}
  ];
  const barY = 28, barH = 38, padX = 18, bw = w - padX*2;
  let x = padX;
  segs.forEach(s => {
    const sw = Math.max(2, bw * (s.val / rawIn));
    ctx.fillStyle = s.color;
    ctx.fillRect(x, barY, sw, barH);
    x += sw;
  });
  segs.forEach((s, idx) => {
    const y = 92 + idx * 27;
    const pct = ((s.val / rawIn) * 100).toFixed(1) + '%';
    ctx.fillStyle = s.color; ctx.fillRect(padX, y - 10, 12, 12);
    ctx.textAlign = 'left';
    ctx.fillStyle = '#e6edf7'; ctx.font = '12.5px Inter,system-ui,sans-serif';
    ctx.fillText(s.label, padX + 20, y);
    ctx.textAlign = 'right';
    ctx.fillStyle = '#94a3b8'; ctx.font = '12px ui-monospace,monospace';
    ctx.fillText(fmtBytes(s.val) + ' (' + pct + ')', w - padX, y);
  });
  ctx.textAlign = 'left';
}

function drawFleetChart(nodes){
  const {ctx, w, h} = prepCanvas('chart-fleet');
  const pad = {l:54, r:18, t:26, b:34};
  const maxMb = Math.max(10, ...nodes.map(n => n.dram_saved_mb)) * 1.22;
  drawGrid(ctx, w, h, pad, maxMb, '');
  if(!nodes.length) return;
  const cw = w - pad.l - pad.r, ch = h - pad.t - pad.b;
  const slot = cw / nodes.length;
  const bw = Math.min(64, Math.max(24, slot * 0.56));
  nodes.forEach((n, i) => {
    const bh = Math.max(4, ch * (n.dram_saved_mb / maxMb));
    const cx = pad.l + i * slot + slot / 2;
    const x = cx - bw / 2;
    const y = pad.t + ch - bh;
    ctx.fillStyle = !n.healthy ? '#fb7185' : (n.mode === 'BpfFaultNative' ? '#38bdf8' : '#a78bfa');
    ctx.fillRect(x, y, bw, bh);

    ctx.textAlign = 'center';
    ctx.fillStyle = '#e2e8f0'; ctx.font = '11px ui-monospace,monospace';
    ctx.fillText(n.dram_saved_mb.toFixed(1) + ' MB', cx, y - 6);

    ctx.fillStyle = '#cbd5e1'; ctx.font = '11.5px ui-monospace,monospace';
    const maxChars = Math.max(12, Math.floor(slot / 7.5));
    const lbl = n.node_id.length > maxChars ? n.node_id.slice(0, maxChars - 1) + '…' : n.node_id;
    ctx.fillText(lbl, cx, h - 11);
  });
  ctx.textAlign = 'left';
}

function setupPolling(){
  clearInterval(pollTimer);
  const ms = parseInt(document.getElementById('sel-poll').value, 10);
  if(ms > 0) pollTimer = setInterval(fetchState, ms);
}

document.getElementById('sel-poll').addEventListener('change', setupPolling);
document.getElementById('sel-currency').addEventListener('change', () => { if(lastState) renderAll(lastState); });
window.addEventListener('resize', () => { if(lastState) renderAll(lastState); });

fetchState();
setupPolling();
</script>
</body>
</html>"##;

    template.to_string()
}
