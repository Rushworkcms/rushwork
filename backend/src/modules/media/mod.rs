//! Pictures and other files. Browsers upload straight to the storage. The worker looks at each file
//! before anyone can use it, and writes every picture again, so only pixels are left of it.
//! A new file is private. It becomes public with the content that shows it, or when somebody opens it.

mod archive;
pub mod bulk;
mod check;
pub mod dto;
pub mod folders;
pub mod handlers;
pub mod history;
mod images;
pub mod moves;
pub mod organize;
pub mod probe;
mod scan;
pub mod service;
mod signature;
pub mod store;
pub mod versions;
mod zip;
