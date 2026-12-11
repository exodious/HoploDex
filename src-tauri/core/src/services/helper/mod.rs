//! The shared core of the confined child processes (008 research.md §8): the
//! confinement, the Windows job object and AppContainer, the frame protocol's framing, and the
//! spawn, time limits and kill-on-exit plumbing that feature 007's TIFF render
//! helper (`services::preview`) and the import helper (`services::import_reader`)
//! both use. What a helper does with its frames is its own mode's.

#[cfg(feature = "desktop")]
pub mod confine;
pub mod frames;
pub mod handle;
#[cfg(windows)]
pub mod job;
