//! Pictures and other files. Browsers upload straight to the storage. The worker looks at each file
//! before anyone can use it, and writes every picture again, so only pixels are left of it.

mod check;
pub mod dto;
pub mod handlers;
mod images;
pub mod service;
mod signature;
pub mod store;
