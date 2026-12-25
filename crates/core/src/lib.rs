//! The Salus archive. This crate decides everything and touches nothing outside
//! its own folder: files, dialogs and the document reader are behind
//! [`salus_link::Host`].

mod app;
mod backup;
mod classify;
mod disclaimer;
mod documents;
mod fault;
mod keys;
mod note;
mod people;
mod search;
mod store;
mod text;
mod vault;

pub use app::{About, Salus};
pub use fault::{Fault, Result};
