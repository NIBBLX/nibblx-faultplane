use crate::cgroup_psi::PsiMetrics;
use crate::ffi::EngineStats;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvictionAggressiveness {
    Conservative,
    Balanced,
    Aggressive,
}

impl EvictionAggressiveness {
    pub fn as_str(&self) -> &'static str {
        match self {
            EvictionAggressiveness::Conservative => "Conservative",
            EvictionAggressiveness::Balanced => "Balanced",
            EvictionAggressiveness::Aggressive => "Aggressive",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyOverride {
    Auto,
    Conservative,
    Balanced,
    Aggressive,
}

impl PolicyOverride {
    pub fn as_str(&self) -> &'static str {
        match self {
            PolicyOverride::Auto => "Auto",
            PolicyOverride::Conservative => "Conservative",
            PolicyOverride::Balanced => "Balanced",
            PolicyOverride::Aggressive => "Aggressive",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s {
            "Auto" | "auto" => Some(Self::Auto),
            "Conservative" | "conservative" => Some(Self::Conservative),
            "Balanced" | "balanced" => Some(Self::Balanced),
            "Aggressive" | "aggressive" => Some(Self::Aggressive),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AutopilotDecision {
    pub aggressiveness: EvictionAggressiveness,
    pub recommended_prefetch_pages: u32,
    pub dram_bytes_saved: u64,
    pub estimated_monthly_savings_usd_per_100_nodes: f64,
    pub psi_throttled: bool,
}

#[derive(Debug, Clone)]
pub struct PolicyAutopilot {
    pub target_p99_us: f64,
    pub max_psi_full_avg10: f64,
    pub override_mode: PolicyOverride,
}

impl PolicyAutopilot {
    pub fn new(target_p99_us: f64, max_psi_full_avg10: f64) -> Self {
        Self {
            target_p99_us,
            max_psi_full_avg10,
            override_mode: PolicyOverride::Auto,
        }
    }

    /// Closed-loop policy tuner: balances DRAM savings against p99 fault latency SLO
    /// and live Linux cgroup v2 PSI (`memory.pressure`) full stall percentage.
    pub fn evaluate(
        &self,
        stats: &EngineStats,
        observed_p99_us: f64,
        psi: &PsiMetrics,
    ) -> AutopilotDecision {
        let dram_bytes_saved = stats.raw_bytes_in.saturating_sub(stats.compressed_bytes_out);
        let psi_throttled = psi.available && psi.full_avg10 > self.max_psi_full_avg10;

        let (aggressiveness, prefetch) = match self.override_mode {
            PolicyOverride::Conservative => (EvictionAggressiveness::Conservative, 2),
            PolicyOverride::Balanced => (EvictionAggressiveness::Balanced, 4),
            PolicyOverride::Aggressive => (EvictionAggressiveness::Aggressive, 8),
            PolicyOverride::Auto => {
                if stats.backpressure_active != 0
                    || psi_throttled
                    || observed_p99_us > self.target_p99_us * 1.5
                {
                    (EvictionAggressiveness::Conservative, 2)
                } else if observed_p99_us <= self.target_p99_us {
                    (EvictionAggressiveness::Aggressive, 8)
                } else {
                    (EvictionAggressiveness::Balanced, 4)
                }
            }
        };

        // Modeled fleet savings anchored to $500/node/mo bare-metal baseline (20-30% density gain)
        let saved_ratio = if stats.raw_bytes_in > 0 {
            (dram_bytes_saved as f64) / (stats.raw_bytes_in as f64)
        } else {
            0.0
        };
        let effective_density_gain = (saved_ratio * 0.30).min(0.30);
        let monthly_savings_100_nodes = 100.0 * 500.0 * effective_density_gain;

        AutopilotDecision {
            aggressiveness,
            recommended_prefetch_pages: prefetch,
            dram_bytes_saved,
            estimated_monthly_savings_usd_per_100_nodes: monthly_savings_100_nodes,
            psi_throttled,
        }
    }
}
