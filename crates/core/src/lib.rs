//! tlab-core: SAT streams, solution enumeration, induced cubical complexes.
//!
//! This crate measures structure. It makes no claim about P vs NP.

pub mod bitset;
pub mod complex;
pub mod formula;
pub mod pyrandom;
pub mod solvers;
pub mod stats;

pub use bitset::SolutionSet;
pub use complex::{build_complex, Cell, CubicalComplex};
pub use formula::{clause_stream, lifecycle_alphas, m_schedule, Clause, ClauseStream, Kind};
