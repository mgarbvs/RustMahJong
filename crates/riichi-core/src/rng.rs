//! Seeded RNG. ChaCha8 — fast, deterministic across platforms.

use rand_chacha::ChaCha8Rng;
use rand::SeedableRng;

pub type GameRng = ChaCha8Rng;

pub fn from_seed(seed: u64) -> GameRng {
    ChaCha8Rng::seed_from_u64(seed)
}
