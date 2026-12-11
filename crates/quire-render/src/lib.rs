//! Tile rendering off the main thread: a priority queue the core refills every frame, worker
//! threads that each own their own PDF documents, and an LRU cache with a byte budget.

pub mod cache;
pub mod compose;
#[cfg(target_os = "macos")]
pub mod pdf;
pub mod queue;
pub mod scheduler;

pub use cache::TileCache;
pub use queue::Queue;
pub use scheduler::{Done, Renderer, Scheduler, Tile};
