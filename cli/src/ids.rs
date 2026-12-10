//! UUIDv7 identities for tasks, Runs and events.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static LAST_MS: AtomicU64 = AtomicU64::new(0);
static COUNTER: AtomicU64 = AtomicU64::new(0);

fn random_bytes(buf: &mut [u8]) {
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(buf).is_ok() {
                return;
            }
        }
    }
    // Fallback: hash of time, process id and a counter.
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let seed = format!("{t}:{}:{n}", std::process::id());
    let h = crate::util::sha256(seed.as_bytes());
    let hex = &h["sha256:".len()..];
    for (i, b) in buf.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[(i * 2) % 64..(i * 2) % 64 + 2], 16).unwrap_or(0);
    }
}

/// A UUIDv7 (RFC 9562): 48-bit Unix milliseconds, then random bits. Monotonic within a process.
pub fn uuid7() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let prev = LAST_MS.load(Ordering::SeqCst);
    let ms = if now > prev { now } else { prev + 1 };
    LAST_MS.store(ms, Ordering::SeqCst);
    let mut b = [0u8; 16];
    random_bytes(&mut b[6..]);
    b[0..6].copy_from_slice(&ms.to_be_bytes()[2..8]);
    b[6] = 0x70 | (b[6] & 0x0f);
    b[8] = 0x80 | (b[8] & 0x3f);
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

pub fn run_id() -> String {
    format!("run-{}", uuid7())
}

pub fn event_id() -> String {
    format!("evt-{}", uuid7())
}

#[cfg(test)]
mod tests {
    #[test]
    fn uuid7_format_and_order() {
        let a = super::uuid7();
        let b = super::uuid7();
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "7");
        assert!(a < b);
    }
}
