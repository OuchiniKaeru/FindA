pub const INITIAL_SCHEMA: &str = include_str!("001_initial.sql");
pub const CONTENT_SCHEMA: &str = include_str!("002_content.sql");

/// 適用順に並べたマイグレーション（すべて冪等）。
pub const MIGRATIONS: &[(&str, &str)] = &[
    ("001_initial", INITIAL_SCHEMA),
    ("002_content", CONTENT_SCHEMA),
];
