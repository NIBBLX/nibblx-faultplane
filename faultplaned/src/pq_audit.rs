use std::fs::File;
use std::io::Read;

use crate::fleet::escape_json;

const MAX_BLACKBOX_EVENTS: usize = 64;
pub const ANTI_REPLAY_WINDOW_BITS: u64 = 1024;

/// Constant-time byte slice equality (0 secret-dependent branches on equal lengths).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Fill buffer from Linux OS CSPRNG (/dev/urandom). Fails closed on error.
pub fn read_os_random_bytes(out: &mut [u8]) -> Result<(), String> {
    let mut f = File::open("/dev/urandom")
        .map_err(|e| format!("failed to open /dev/urandom: {}", e))?;
    f.read_exact(out)
        .map_err(|e| format!("failed to read OS CSPRNG: {}", e))
}

/// Generate a cryptographically random 256-bit (64-hex-char) API Bearer token.
pub fn generate_random_hex_token() -> Result<String, String> {
    let mut raw = [0u8; 32];
    read_os_random_bytes(&mut raw)?;
    let mut s = String::with_capacity(64);
    for b in raw {
        s.push_str(&format!("{:02x}", b));
    }
    Ok(s)
}

/// Parse a 64-hex-char KMS/Env master key into 32 raw bytes.
pub fn parse_hex_key_32(hex: &str) -> Option<[u8; 32]> {
    let trimmed = hex.trim();
    if trimmed.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        let byte_str = trimmed.get(i * 2..i * 2 + 2)?;
        *slot = u8::from_str_radix(byte_str, 16).ok()?;
    }
    Some(out)
}

/// Validate a fleet node ID to prevent XSS, path traversal, or control-character injection.
pub fn is_valid_node_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
}

fn arx_chi_permute(s: &mut [u64; 4]) {
    for r in 0..8u64 {
        s[0] = s[0]
            .wrapping_add(s[1])
            .wrapping_add(0x9E37_79B9_7F4A_7C15u64 ^ r);
        s[3] = (s[3] ^ s[0]).rotate_left(32);
        s[2] = s[2].wrapping_add(s[3]);
        s[1] = (s[1] ^ s[2]).rotate_left(24);
        s[0] = s[0].wrapping_add(s[1]);
        s[3] = (s[3] ^ s[0]).rotate_left(16);
        s[2] = s[2].wrapping_add(s[3]);
        s[1] = (s[1] ^ s[2]).rotate_left(63);

        let t0 = s[0] ^ ((!s[1]) & s[2]);
        let t1 = s[1] ^ ((!s[2]) & s[3]);
        let t2 = s[2] ^ ((!s[3]) & s[0]);
        let t3 = s[3] ^ ((!s[0]) & s[1]);
        s[0] = t0;
        s[1] = t1;
        s[2] = t2;
        s[3] = t3;
    }
}

pub fn format_hash_hex(h: [u64; 2]) -> String {
    format!("{:016x}{:016x}", h[0], h[1])
}

/// Real keyed 128-bit ARX-Chi MAC for authenticated remote fleet heartbeats.
pub fn compute_fleet_mac(secret: &str, seq: u64, body: &str) -> String {
    let mut state = [
        0x4E49_4242_4C58_4D41u64, // "NIBBLXMA"
        0x435F_464C_4545_5431u64, // "C_FLEET1"
        seq ^ 0xBF58_476D_1CE4_E5B9u64,
        ((secret.len() as u64) << 32) | (body.len() as u64),
    ];
    arx_chi_permute(&mut state);
    for chunk in secret.as_bytes().chunks(8) {
        let mut w = 0u64;
        for (i, &b) in chunk.iter().enumerate() {
            w |= (b as u64) << (i * 8);
        }
        state[0] ^= w;
        arx_chi_permute(&mut state);
    }
    for chunk in body.as_bytes().chunks(8) {
        let mut w = 0u64;
        for (i, &b) in chunk.iter().enumerate() {
            w |= (b as u64) << (i * 8);
        }
        state[1] ^= w;
        arx_chi_permute(&mut state);
    }
    format_hash_hex([state[0] ^ state[2], state[1] ^ state[3]])
}

#[derive(Debug, PartialEq, Eq)]
pub enum FleetAuthError {
    InvalidMac,
    ReplayDetected,
}

/// Real 1024-packet Anti-Replay Sliding Window + Keyed MAC verifier for fleet heartbeats.
#[derive(Debug, Clone)]
pub struct FleetAuthGuard {
    highest_seq: u64,
    bitmap: [u64; 16], // 16 * 64 = 1024 sequence window
    pub signed_verified: u64,
    pub replays_blocked: u64,
    pub mac_failures: u64,
}

impl FleetAuthGuard {
    pub fn new() -> Self {
        Self {
            highest_seq: 0,
            bitmap: [0u64; 16],
            signed_verified: 0,
            replays_blocked: 0,
            mac_failures: 0,
        }
    }

    pub fn verify_and_record(
        &mut self,
        secret: &str,
        seq: u64,
        tag_hex: &str,
        body: &str,
    ) -> Result<(), FleetAuthError> {
        if seq == 0 {
            self.replays_blocked += 1;
            return Err(FleetAuthError::ReplayDetected);
        }
        let expected = compute_fleet_mac(secret, seq, body);
        if !ct_eq(expected.as_bytes(), tag_hex.trim().as_bytes()) {
            self.mac_failures += 1;
            return Err(FleetAuthError::InvalidMac);
        }

        if seq > self.highest_seq {
            let shift = seq - self.highest_seq;
            if shift >= ANTI_REPLAY_WINDOW_BITS {
                self.bitmap = [0u64; 16];
            } else {
                // Shift 1024-bit window left by `shift`
                let word_shift = (shift / 64) as usize;
                let bit_shift = (shift % 64) as u32;
                let mut next = [0u64; 16];
                for i in (0..16).rev() {
                    if i >= word_shift {
                        let mut v = self.bitmap[i - word_shift] << bit_shift;
                        if bit_shift > 0 && i > word_shift {
                            v |= self.bitmap[i - word_shift - 1] >> (64 - bit_shift);
                        }
                        next[i] = v;
                    }
                }
                self.bitmap = next;
            }
            self.bitmap[0] |= 1u64;
            self.highest_seq = seq;
            self.signed_verified += 1;
            Ok(())
        } else {
            let delta = self.highest_seq - seq;
            if delta >= ANTI_REPLAY_WINDOW_BITS {
                self.replays_blocked += 1;
                return Err(FleetAuthError::ReplayDetected);
            }
            let word = (delta / 64) as usize;
            let bit = (delta % 64) as u32;
            let mask = 1u64 << bit;
            if (self.bitmap[word] & mask) != 0 {
                self.replays_blocked += 1;
                return Err(FleetAuthError::ReplayDetected);
            }
            self.bitmap[word] |= mask;
            self.signed_verified += 1;
            Ok(())
        }
    }
}

/// NIBBLX BlackBox v1 tamper-evident hash-chained audit entry.
#[derive(Debug, Clone)]
pub struct BlackBoxEntry {
    pub seq: u64,
    pub ts_sec: u64,
    pub severity: String,
    pub message: String,
    pub prev_hash: [u64; 2],
    pub entry_hash: [u64; 2],
}

fn compute_entry_hash(
    prev: [u64; 2],
    seq: u64,
    ts_sec: u64,
    severity: &str,
    message: &str,
) -> [u64; 2] {
    let mut state = [
        prev[0] ^ 0x4E49_4242_4C58_3331u64, // "NIBBLX31"
        prev[1] ^ seq.wrapping_mul(0xBF58_476D_1CE4_E5B9u64),
        ts_sec ^ 0x94D0_49BB_1331_11EBu64,
        (severity.len() as u64) << 32 | (message.len() as u64),
    ];
    arx_chi_permute(&mut state);

    for chunk in severity.as_bytes().chunks(8) {
        let mut word = 0u64;
        for (i, &b) in chunk.iter().enumerate() {
            word |= (b as u64) << (i * 8);
        }
        state[0] ^= word;
        arx_chi_permute(&mut state);
    }
    for chunk in message.as_bytes().chunks(8) {
        let mut word = 0u64;
        for (i, &b) in chunk.iter().enumerate() {
            word |= (b as u64) << (i * 8);
        }
        state[1] ^= word;
        arx_chi_permute(&mut state);
    }
    [state[0] ^ state[2], state[1] ^ state[3]]
}

#[derive(Debug, Clone)]
pub struct BlackBoxAuditLog {
    entries: Vec<BlackBoxEntry>,
    next_seq: u64,
    head_hash: [u64; 2],
}

impl BlackBoxAuditLog {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            next_seq: 1,
            head_hash: [0x6A09_E667_F3BC_C908u64, 0xBB67_AE85_84CA_A73Bu64],
        }
    }

    pub fn append(&mut self, ts_sec: u64, severity: &str, message: String) {
        let seq = self.next_seq;
        let prev_hash = self.head_hash;
        let entry_hash = compute_entry_hash(prev_hash, seq, ts_sec, severity, &message);
        self.head_hash = entry_hash;
        self.next_seq += 1;

        if self.entries.len() >= MAX_BLACKBOX_EVENTS {
            self.entries.remove(0);
        }
        self.entries.push(BlackBoxEntry {
            seq,
            ts_sec,
            severity: severity.to_string(),
            message,
            prev_hash,
            entry_hash,
        });
    }

    pub fn verify_chain(&self) -> bool {
        for (idx, e) in self.entries.iter().enumerate() {
            if idx > 0 && e.prev_hash != self.entries[idx - 1].entry_hash {
                return false;
            }
            let expected = compute_entry_hash(e.prev_hash, e.seq, e.ts_sec, &e.severity, &e.message);
            if expected != e.entry_hash {
                return false;
            }
        }
        if let Some(last) = self.entries.last() {
            if last.entry_hash != self.head_hash {
                return false;
            }
        }
        true
    }

    pub fn root_hash_hex(&self) -> String {
        format_hash_hex(self.head_hash)
    }

    pub fn total_events(&self) -> u64 {
        self.next_seq.saturating_sub(1)
    }

    pub fn to_json(&self) -> String {
        let mut out = String::from("[");
        for (i, a) in self.entries.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let full_hex = format_hash_hex(a.entry_hash);
            let short_hex = &full_hex[..12];
            out.push_str(&format!(
                "{{\"seq\":{},\"ts_sec\":{},\"severity\":\"{}\",\"message\":\"{}\",\"hash\":\"{}\"}}",
                a.seq,
                a.ts_sec,
                escape_json(&a.severity),
                escape_json(&a.message),
                short_hex
            ));
        }
        out.push(']');
        out
    }

    pub fn to_ndjson(&self) -> String {
        let mut out = String::new();
        for a in &self.entries {
            out.push_str(&format!(
                "{{\"seq\":{},\"ts_sec\":{},\"severity\":\"{}\",\"message\":\"{}\",\"prev_hash\":\"{}\",\"hash\":\"{}\"}}\n",
                a.seq,
                a.ts_sec,
                escape_json(&a.severity),
                escape_json(&a.message),
                format_hash_hex(a.prev_hash),
                format_hash_hex(a.entry_hash)
            ));
        }
        out
    }

    #[cfg(test)]
    pub fn tamper_last_message_for_test(&mut self, forged: &str) {
        if let Some(last) = self.entries.last_mut() {
            last.message = forged.to_string();
        }
    }
}
