pub mod admin;
pub mod api_keys;
pub mod browser_sessions;
pub mod connect;
pub mod direct;
pub mod handoffs;
pub mod live_sessions;
pub mod logins;
pub mod oauth;
pub mod profiles;
pub mod session_events;
pub mod sessions;
pub mod store;
pub mod users;
pub mod waitlist;

pub use store::open;

use rand::Rng;

const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// A random id, long enough (95 bits) that two never collide in practice.
pub fn generate_id() -> String {
    let mut rng = rand::thread_rng();
    (0..16).map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char).collect()
}
