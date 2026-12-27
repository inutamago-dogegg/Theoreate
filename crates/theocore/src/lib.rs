//! Theoシリーズの共通部品。約束は docs/Theocore-Build.md にある。
#[cfg(feature = "bridge")]
pub mod bridge;
#[cfg(feature = "history")]
pub mod history;
#[cfg(any(feature = "store", feature = "works"))]
mod name;
#[cfg(any(feature = "history", feature = "store", feature = "works"))]
mod patient;
#[cfg(any(feature = "store", feature = "history"))]
mod shared;
#[cfg(any(feature = "store", feature = "history"))]
pub mod state;
#[cfg(feature = "store")]
pub mod store;
#[cfg(all(unix, any(feature = "history", feature = "store", feature = "works")))]
mod sync;
#[cfg(feature = "works")]
pub mod works;
