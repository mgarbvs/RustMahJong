//! riichi-ai: heuristic AI agents for Riichi mahjong.

pub mod agent;
pub mod eval;
pub mod heuristic;

#[cfg(test)]
mod tests;

pub use agent::{Agent, RandomAgent};
pub use heuristic::HeuristicAgent;
