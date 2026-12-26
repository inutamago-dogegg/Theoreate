//! Theoシリーズの共通部品。約束は docs/Theocore-Build.md にある。
#[cfg(feature = "bridge")]
pub mod bridge;
#[cfg(any(feature = "store", feature = "works"))]
mod name;
#[cfg(feature = "store")]
pub mod store;
#[cfg(all(unix, any(feature = "store", feature = "works")))]
mod sync;
#[cfg(feature = "works")]
pub mod works;
