//! SQLite による FindA インデックスストレージ。

pub mod database;
pub mod migrations;
pub mod repository;

pub use database::{open_database, open_in_memory};
pub use repository::SqliteRepository;
