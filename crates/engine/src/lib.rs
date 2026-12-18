//! tlab-engine: scheduling, events, checkpoints and outputs for lifecycle runs.

pub mod analysis;
pub mod certs;
pub mod crossval;
pub mod output;
pub mod run;
pub mod score;

pub use analysis::{analyze, AnalyzeOpts, Row};
pub use run::{run, run_family, Event, FamilyRecord, RunConfig};
