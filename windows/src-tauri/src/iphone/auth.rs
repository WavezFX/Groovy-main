// Pairing and request signing for the iPhone web app (docs/IPHONE_WEB.md, "Security").
//
// Pairing: the laptop shows a QR whose link carries, after the `#` (so it is never sent over the
// network), a one-time offer id and a 256-bit secret. The phone proves it holds the secret with an
// HMAC, the offer is used up, and both sides derive the device key from the secret and the new
// device id. The key itself never crosses the network, which keeps it safe on the plain-HTTP
// home Wi-Fi address too.
//
// Requests: every one is signed with the device key over the method, the path, a timestamp, a
// one-time nonce and the SHA-256 of the body. A signature outside ±CLOCK_SKEW_MS, a nonce already
// seen, an unknown device or a wrong signature is refused, and repeated failures from one address
// lock it out for a while (brute force). Pure code: the server and the tests share it.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;

use ring::rand::{SecureRandom, SystemRandom};
use ring::{digest, hmac};

/// How long a QR stays usable.
pub const OFFER_TTL_MS: u64 = 10 * 60 * 1000;
/// How far a phone's clock may be from the laptop's.
pub const CLOCK_SKEW_MS: u64 = 2 * 60 * 1000;
/// Failed attempts from one address before it is locked out.
pub const MAX_FAILS: u32 = 8;
pub const FAIL_WINDOW_MS: u64 = 10 * 60 * 1000;
pub const LOCKOUT_MS: u64 = 10 * 60 * 1000;
/// Most phones paired at once (their keys share one keystore entry, which Windows caps at 2560 bytes).
pub const MAX_DEVICES: usize = 4;
const MAX_NAME: usize = 40;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

pub fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    let mut b = [0u8; N];
    SystemRandom::new().fill(&mut b).map_err(|_| "no secure random source".to_string())?;
    Ok(b)
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, data).as_ref())
}

fn mac(key: &[u8], msg: &str) -> Vec<u8> {
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), msg.as_bytes()).as_ref().to_vec()
}

/// The device key both sides derive from the pairing secret.
pub fn device_key(secret: &[u8], device_id: &str) -> Vec<u8> {
    mac(secret, &format!("groovy-device-key|{device_id}"))
}

/// What a phone signs to use an offer.
pub fn pair_message(offer: &str, time: u64, nonce: &str, name: &str) -> String {
    format!("pair|{offer}|{time}|{nonce}|{name}")
}

/// What a phone signs for a request.
pub fn request_message(method: &str, path: &str, time: u64, nonce: &str, body_sha: &str) -> String {
    format!("{method}|{path}|{time}|{nonce}|{body_sha}")
}

pub fn sign(key: &[u8], msg: &str) -> String {
    hex(&mac(key, msg))
}

/// A phone's name, as the laptop lists it: printable, short.
pub fn clean_name(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
    let n = n.trim().to_string();
    if n.is_empty() {
        "iPhone".into()
    } else {
        n
    }
}

fn is_id(s: &str) -> bool {
    (8..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub id: String,
    pub secret: Vec<u8>,
    pub expires: u64,
}

impl Offer {
    pub fn new(now: u64) -> Result<Offer, String> {
        Ok(Offer { id: hex(&random_bytes::<8>()?), secret: random_bytes::<32>()?.to_vec(), expires: now + OFFER_TTL_MS })
    }

    /// The part after `#` in the QR link: never sent to the laptop by the browser.
    pub fn fragment(&self) -> String {
        format!("p={}.{}", self.id, hex(&self.secret))
    }
}

/// A paired phone, with its key (kept in the OS keystore by the caller).
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub key: Vec<u8>,
    pub added: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Too many failures from this address: try later.
    Locked,
    /// No such offer, used, or expired.
    Expired,
    /// Wrong signature, unknown device, bad fields.
    Denied,
    /// The timestamp is too far off.
    Clock,
    /// This nonce was already used.
    Replay,
    /// Too many phones paired.
    Full,
}

impl Refusal {
    pub fn status(self) -> u16 {
        match self {
            Refusal::Locked => 429,
            Refusal::Full => 409,
            Refusal::Expired => 410,
            _ => 401,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Refusal::Locked => "locked",
            Refusal::Expired => "expired",
            Refusal::Denied => "denied",
            Refusal::Clock => "clock",
            Refusal::Replay => "replay",
            Refusal::Full => "full",
        }
    }
}

#[derive(Default)]
struct Fails {
    times: VecDeque<u64>,
    locked_until: u64,
}

/// The signed headers of one request.
pub struct Signed<'a> {
    pub device: &'a str,
    pub time: u64,
    pub nonce: &'a str,
    pub sig: &'a str,
}

#[derive(Default)]
pub struct Auth {
    offer: Option<Offer>,
    devices: Vec<Device>,
    /// Nonces seen per device within the clock window.
    seen: HashMap<String, VecDeque<(u64, String)>>,
    fails: HashMap<IpAddr, Fails>,
}

impl Auth {
    pub fn new(devices: Vec<Device>) -> Auth {
        Auth { devices, ..Default::default() }
    }

    #[cfg(test)]
    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    pub fn set_offer(&mut self, offer: Offer) {
        self.offer = Some(offer);
    }

    #[cfg(test)]
    pub fn offer(&self) -> Option<&Offer> {
        self.offer.as_ref()
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.devices.len();
        self.devices.retain(|d| d.id != id);
        self.seen.remove(id);
        before != self.devices.len()
    }

    fn locked(&mut self, ip: IpAddr, now: u64) -> bool {
        self.fails.get(&ip).is_some_and(|f| f.locked_until > now)
    }

    fn fail(&mut self, ip: IpAddr, now: u64, why: Refusal) -> Refusal {
        let f = self.fails.entry(ip).or_default();
        f.times.push_back(now);
        while f.times.front().is_some_and(|&t| t + FAIL_WINDOW_MS < now) {
            f.times.pop_front();
        }
        if f.times.len() as u32 >= MAX_FAILS {
            f.locked_until = now + LOCKOUT_MS;
            f.times.clear();
        }
        // Old entries go so the map can't grow without end.
        if self.fails.len() > 1024 {
            self.fails.retain(|_, f| f.locked_until > now || !f.times.is_empty());
        }
        why
    }

    fn clock_ok(time: u64, now: u64) -> bool {
        time.abs_diff(now) <= CLOCK_SKEW_MS
    }

    /// A nonce never seen for this device within the window; remembers it.
    fn fresh(&mut self, device: &str, nonce: &str, now: u64) -> bool {
        let q = self.seen.entry(device.to_string()).or_default();
        while q.front().is_some_and(|(t, _)| t + 2 * CLOCK_SKEW_MS < now) {
            q.pop_front();
        }
        if q.iter().any(|(_, n)| n == nonce) {
            return false;
        }
        if q.len() >= 4096 {
            q.pop_front();
        }
        q.push_back((now, nonce.to_string()));
        true
    }

    /// Uses the offer: the new device (whose key the caller stores), or why not.
    pub fn pair(&mut self, ip: IpAddr, offer_id: &str, time: u64, nonce: &str, name: &str, sig: &str, now: u64) -> Result<Device, Refusal> {
        if self.locked(ip, now) {
            return Err(Refusal::Locked);
        }
        let Some(offer) = self.offer.clone() else { return Err(self.fail(ip, now, Refusal::Expired)) };
        if !constant_eq(offer.id.as_bytes(), offer_id.as_bytes()) {
            return Err(self.fail(ip, now, Refusal::Expired));
        }
        if offer.expires <= now {
            self.offer = None;
            return Err(self.fail(ip, now, Refusal::Expired));
        }
        if !Self::clock_ok(time, now) {
            return Err(self.fail(ip, now, Refusal::Clock));
        }
        let want = sign(&offer.secret, &pair_message(offer_id, time, nonce, name));
        if !constant_eq(want.as_bytes(), sig.as_bytes()) {
            return Err(self.fail(ip, now, Refusal::Denied));
        }
        if self.devices.len() >= MAX_DEVICES {
            return Err(Refusal::Full);
        }
        // One use only.
        self.offer = None;
        let id = hex(&random_bytes::<8>().map_err(|_| Refusal::Denied)?);
        let d = Device { key: device_key(&offer.secret, &id), id, name: clean_name(name), added: now };
        self.devices.push(d.clone());
        Ok(d)
    }

    /// Checks one signed request. The device id on success.
    pub fn verify(&mut self, ip: IpAddr, s: &Signed, method: &str, path: &str, body_sha: &str, now: u64) -> Result<String, Refusal> {
        if self.locked(ip, now) {
            return Err(Refusal::Locked);
        }
        if !is_id(s.device) || !is_id(s.nonce) || s.sig.len() != 64 {
            return Err(self.fail(ip, now, Refusal::Denied));
        }
        let Some(key) = self.devices.iter().find(|d| d.id == s.device).map(|d| d.key.clone()) else {
            return Err(self.fail(ip, now, Refusal::Denied));
        };
        if !Self::clock_ok(s.time, now) {
            return Err(Refusal::Clock);
        }
        let want = sign(&key, &request_message(method, path, s.time, s.nonce, body_sha));
        if !constant_eq(want.as_bytes(), s.sig.as_bytes()) {
            return Err(self.fail(ip, now, Refusal::Denied));
        }
        if !self.fresh(s.device, s.nonce, now) {
            return Err(Refusal::Replay);
        }
        if let Some(f) = self.fails.get_mut(&ip) {
            f.times.clear();
        }
        Ok(s.device.to_string())
    }
}

/// Parses the `p=<offer>.<secret>` fragment (the phone's side; used by the tests' client).
#[cfg(test)]
pub fn parse_fragment(frag: &str) -> Option<(String, Vec<u8>)> {
    let rest = frag.trim_start_matches('#').strip_prefix("p=")?;
    let (id, secret) = rest.split_once('.')?;
    Some((id.to_string(), unhex(secret)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const IP: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 20));
    const T0: u64 = 1_800_000_000_000;

    fn paired() -> (Auth, Device) {
        let mut a = Auth::default();
        let offer = Offer::new(T0).unwrap();
        a.set_offer(offer.clone());
        let sig = sign(&offer.secret, &pair_message(&offer.id, T0, "aabbccdd00112233", "Sam's iPhone"));
        let d = a.pair(IP, &offer.id, T0, "aabbccdd00112233", "Sam's iPhone", &sig, T0).unwrap();
        assert_eq!(d.key, device_key(&offer.secret, &d.id), "both sides derive the same key");
        (a, d)
    }

    fn req(a: &mut Auth, d: &Device, nonce: &str, time: u64, now: u64) -> Result<String, Refusal> {
        let body = sha256_hex(b"{}");
        let sig = sign(&d.key, &request_message("POST", "/api/chat", time, nonce, &body));
        a.verify(IP, &Signed { device: &d.id, time, nonce, sig: &sig }, "POST", "/api/chat", &body, now)
    }

    #[test]
    fn pairs_once_with_the_secret() {
        let (mut a, d) = paired();
        assert_eq!(d.name, "Sam's iPhone");
        assert!(a.offer().is_none(), "the offer is used up");
        // The same QR again is refused.
        let sig = sign(&[0u8; 32], &pair_message("x", T0, "n", "x"));
        assert_eq!(a.pair(IP, "0011223344556677", T0, "aabbccdd00112233", "x", &sig, T0).unwrap_err(), Refusal::Expired);
        assert_eq!(a.devices().len(), 1);
    }

    #[test]
    fn a_wrong_secret_or_an_old_offer_is_refused() {
        let mut a = Auth::default();
        let offer = Offer::new(T0).unwrap();
        a.set_offer(offer.clone());
        let bad = sign(&[7u8; 32], &pair_message(&offer.id, T0, "aabbccdd00112233", "x"));
        assert_eq!(a.pair(IP, &offer.id, T0, "aabbccdd00112233", "x", &bad, T0).unwrap_err(), Refusal::Denied);
        assert!(a.offer().is_some(), "a wrong try doesn't burn the offer");
        let late = T0 + OFFER_TTL_MS + 1;
        let sig = sign(&offer.secret, &pair_message(&offer.id, late, "aabbccdd00112233", "x"));
        assert_eq!(a.pair(IP, &offer.id, late, "aabbccdd00112233", "x", &sig, late).unwrap_err(), Refusal::Expired);
        assert!(a.devices().is_empty());
    }

    #[test]
    fn signed_requests_pass_and_replays_fail() {
        let (mut a, d) = paired();
        assert_eq!(req(&mut a, &d, "0123456789abcdef", T0, T0), Ok(d.id.clone()));
        assert_eq!(req(&mut a, &d, "0123456789abcdef", T0, T0 + 5), Err(Refusal::Replay));
        assert_eq!(req(&mut a, &d, "0123456789abcdee", T0, T0 + 5), Ok(d.id.clone()));
    }

    #[test]
    fn stale_or_future_timestamps_fail() {
        let (mut a, d) = paired();
        assert_eq!(req(&mut a, &d, "1111111111111111", T0, T0 + CLOCK_SKEW_MS + 1), Err(Refusal::Clock));
        assert_eq!(req(&mut a, &d, "2222222222222222", T0 + CLOCK_SKEW_MS + 1, T0), Err(Refusal::Clock));
    }

    #[test]
    fn tampered_body_or_path_fails() {
        let (mut a, d) = paired();
        let sig = sign(&d.key, &request_message("POST", "/api/chat", T0, "3333333333333333", &sha256_hex(b"{}")));
        let s = Signed { device: &d.id, time: T0, nonce: "3333333333333333", sig: &sig };
        assert_eq!(a.verify(IP, &s, "POST", "/api/chat", &sha256_hex(b"{\"x\":1}"), T0), Err(Refusal::Denied));
        assert_eq!(a.verify(IP, &s, "POST", "/api/decide", &sha256_hex(b"{}"), T0), Err(Refusal::Denied));
    }

    #[test]
    fn brute_force_locks_the_address_out() {
        let (mut a, d) = paired();
        let fake = Device { key: vec![9; 32], ..d.clone() };
        for i in 0..MAX_FAILS {
            assert_eq!(req(&mut a, &fake, &format!("{:016x}", i), T0, T0), Err(Refusal::Denied));
        }
        // Even the right key is now refused from that address, until the lockout ends.
        assert_eq!(req(&mut a, &d, "4444444444444444", T0, T0 + 1), Err(Refusal::Locked));
        assert_eq!(req(&mut a, &d, "5555555555555555", T0 + LOCKOUT_MS + 2, T0 + LOCKOUT_MS + 2), Ok(d.id.clone()));
    }

    #[test]
    fn removed_devices_are_refused() {
        let (mut a, d) = paired();
        assert!(a.remove(&d.id));
        assert_eq!(req(&mut a, &d, "6666666666666666", T0, T0), Err(Refusal::Denied));
    }

    #[test]
    fn fragment_round_trip() {
        let o = Offer::new(T0).unwrap();
        assert_eq!(parse_fragment(&format!("#{}", o.fragment())), Some((o.id.clone(), o.secret.clone())));
        assert_eq!(clean_name("  \u{7}  "), "iPhone");
    }
}
