//! Shared types and protocol for MX Bikes Multiplayer
//!
//! This crate defines all network messages, game state structures,
//! and serialization logic used by both client and server.

pub mod protocol;
pub mod types;
pub mod serialization;

pub use protocol::*;
pub use types::*;
pub use serialization::*;