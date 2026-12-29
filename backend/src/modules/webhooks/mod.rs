//! Tells other computers what happened, following the Standard Webhooks description.
//! A message names what changed. It never holds content, so a wrong address leaks no draft.

pub mod dto;
pub mod handlers;
pub mod sender;
pub mod signature;
pub mod store;
