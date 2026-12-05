//! SNTP (RFC 4330): ask a time server what time it is.
pub const PORT: u16 = 123;
/// Seconds from 1900 (NTP's era 0) to 1970.
const TO_UNIX: u64 = 2_208_988_800;

pub fn request() -> [u8; 48] { let mut b = [0u8; 48]; b[0] = 0x23; b }   // version 4, client

/// The server's transmit time in seconds since 1970; None for anything that is not a usable reply.
pub fn unix_time(b: &[u8]) -> Option<u64> {
    if b.len() < 48 || b[0] & 7 != 4 || b[1] == 0 { return None; }      // mode server, stratum 0 = "go away"
    let secs = u32::from_be_bytes([b[40], b[41], b[42], b[43]]) as u64;
    if secs == 0 { return None; }
    // times before 1968 belong to the next era, which starts in 2036
    let secs = if secs < 0x8000_0000 { secs + (1 << 32) } else { secs };
    Some(secs - TO_UNIX)
}

/// (year, month, day, hour, minute, second) in UTC of a Unix time.
pub fn civil(t: u64) -> (u64, u64, u64, u64, u64, u64) {
    let (days, s) = (t / 86400, t % 86400);
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as u64, m, d, s / 3600, s / 60 % 60, s % 60)
}
