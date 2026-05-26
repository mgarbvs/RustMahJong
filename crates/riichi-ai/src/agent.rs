//! Agent trait and RandomAgent.

use rand::Rng;
use rand_chacha::ChaCha8Rng;
use rand::SeedableRng;
use riichi_core::{
    action::Action,
    engine::{LegalActions, PlayerView},
    state::DecisionKind,
    tile::Tile,
};

/// An agent that can decide what action to take given a view and legal actions.
pub trait Agent {
    fn act(&mut self, view: &PlayerView, legal: &LegalActions) -> Action;
    fn name(&self) -> &str {
        "agent"
    }
}

/// Agent that picks uniformly at random from legal actions.
/// In call windows it passes (to avoid needing to know the discard tile kind).
/// On draws it discards the last tile drawn (or any tile if no draw).
#[derive(Debug)]
pub struct RandomAgent {
    rng: ChaCha8Rng,
}

impl RandomAgent {
    pub fn new(seed: u64) -> Self {
        RandomAgent { rng: ChaCha8Rng::seed_from_u64(seed) }
    }
}

impl Agent for RandomAgent {
    fn name(&self) -> &str {
        "random"
    }

    fn act(&mut self, view: &PlayerView, legal: &LegalActions) -> Action {
        // Win first — always take a win if legal.
        if legal.can_tsumo {
            return Action::Tsumo;
        }
        if legal.can_ron {
            return Action::Ron;
        }

        // In a call window: pass (simplest safe option).
        if view.current_decision.kind == DecisionKind::CallWindow {
            return Action::Pass;
        }

        // Discard phase: pick a random legal discard.
        if !legal.can_discard.is_empty() {
            // Occasionally declare riichi if eligible.
            if !legal.can_riichi.is_empty() && self.rng.gen_bool(0.5) {
                let idx = self.rng.gen_range(0..legal.can_riichi.len());
                return Action::Discard {
                    tile: Tile::new(legal.can_riichi[idx]),
                    riichi: true,
                };
            }
            let idx = self.rng.gen_range(0..legal.can_discard.len());
            return Action::Discard { tile: Tile::new(legal.can_discard[idx]), riichi: false };
        }

        // Fallback
        Action::Pass
    }
}
