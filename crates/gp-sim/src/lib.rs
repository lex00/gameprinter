//! The deterministic simulation that every model runtime shares
//! (docs/interpreter.md). The interpreter (`gp-interp`) compiles a model
//! into a [`Spec`] and steps a [`World`] with [`step`]; a generated build
//! does the same with the same functions, so the two agree frame for frame
//! and their canonical state hashes match.
//!
//! - [`fx`]: fixed-point numbers, the only numbers game logic reads.
//! - [`trig`]: sine, cosine, arctangent and length, in fixed point.
//! - [`motion`]: a slide, a spring and a bounce, for a game's hook code.
//! - [`rng`]: the seeded random number generator kept in the world.
//! - [`spec`]: a game as the simulation runs it.
//! - [`world`]: the state that changes, with its canonical bytes.
//! - [`systems`]: one function per system, in [`Spec::order`], and [`step`].
//! - [`springboard`]: the springboard component, which holds and throws
//!   a player.
//! - [`draws`]: a random draws script, the original's draws a lockstep
//!   rebuild takes in place of its generator's.
//! - [`ext`]: the `ext` boundary, hand-written hooks as an [`ext::Ext`] trait.
//! - [`block`]: a game's own block of state, bytes only its hooks read.
//! - [`input`]: the analog axes and the pointer a frame may hold.
//! - [`mechanic`]: mechanic records, what each component and hook is, as data.
//! - [`save`]: the save record a player's save slot holds.
//! - [`scenes`]: the scene player, which plays a model's scripted scenes.
//! - [`objects`]: an object table worked in slot order.
//! - [`reads`]: what a run reads of its spec, noted for the scorer.
//! - [`routine`]: a routine's chart and the hook of its actors.
//!
//! Determinism: a fixed timestep (one call to [`step`] per frame), the
//! random number generator's state in the world, no clock, no floats, no
//! hash-map iteration, and systems in an explicit order.

/// The simulation API a hook crate sees (`Ext`, `ExtCx`, `World`, `Spec`),
/// as major.minor. A package's `sim-api` names the major it needs. An added
/// method with a default is a minor change, since every hook crate still
/// builds and runs as before; a changed or removed one is a major change.
/// 1.1 added [`Ext::sound_requests`]; 1.2 added [`trig`], [`motion`] and
/// [`Fx`]'s divide, root and product toward zero; 1.3 added
/// [`ExtCx::axis`], [`ExtCx::pointer`] and [`ExtCx::pointer_pressed`]; 1.4
/// added the game's own block ([`block`]): [`Ext::block_version`],
/// [`ExtCx::block`], [`ExtCx::block_mut`], [`ExtCx::set_block`] and
/// [`ExtCx::resize_block`]; 1.5 added [`routine`]; 1.6 added
/// [`Ext::plays_ahead`].
pub const SIM_API: &str = "1.6";

pub mod block;
pub mod board;
pub mod draws;
pub mod ext;
pub mod fx;
pub mod input;
pub mod layout;
pub mod mechanic;
pub mod motion;
pub mod objects;
pub mod plays;
pub mod reads;
pub mod rng;
pub mod routine;
pub mod save;
pub mod scenes;
pub mod spec;
pub mod springboard;
pub mod systems;
pub mod trig;
pub mod work;
pub mod world;

pub use draws::DrawScript;
pub use ext::{Ext, ExtCx, Exts};
pub use fx::Fx;
pub use input::{Analog, Pointer};
pub use spec::Spec;
pub use systems::{Event, step, step_input, step_pads, step_with_draws, step_with_ext};
pub use world::World;
