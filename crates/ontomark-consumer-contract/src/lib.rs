//! A breaking change to an Ontomark crate API that a known consumer uses must
//! fail here, in Ontomark, before release.
//!
//! The consumers cannot be built in this repository's CI: the Loom needs a
//! sibling `ruvector` checkout, VisionClaw is a very large workspace, and
//! their pins of `ontomark-compile` (0.9.0, 0.6.3) are semver-incompatible
//! with the current crate, so a `[patch]` cannot substitute the working tree.
//! This crate is the next best thing that does run: for each consumer, one
//! module whose tests use *exactly* the public items that consumer imports,
//! the way the consumer uses them, with explicit types, so that removing an
//! item or changing a signature, a field set or a trait it relies on stops
//! compiling.
//!
//! * [`loom`]: the Loom (`DreamLab-AI/loom`).
//! * [`visionclaw`]: VisionClaw (`DreamLab-AI/VisionClaw`).
//!
//! The code is in `#[cfg(test)]` modules; run it with
//! `cargo test -p ontomark-consumer-contract`. The modules' documentation
//! names the commit each consumer was read at and the `file:line` of every
//! use covered. When a consumer moves its pin or adds a use, update the module
//! in the same change as the Ontomark release that matters to it.

pub mod loom;
pub mod visionclaw;
