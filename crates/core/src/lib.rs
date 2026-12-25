//! The Salus archive. This crate decides everything and touches nothing outside
//! its own folder: files, dialogs and the document reader are behind
//! [`salus_link::Host`].

mod app;
mod backup;
mod calendar;
mod classify;
mod disclaimer;
mod documents;
mod extract;
mod fault;
mod garmin;
mod keys;
mod note;
mod people;
mod search;
mod store;
mod text;
mod trends;
mod updates;
mod vault;

pub use app::{About, Salus};
pub use fault::{Fault, Result};
