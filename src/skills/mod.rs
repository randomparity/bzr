pub(crate) mod embedded;
pub(crate) mod installer;
pub(crate) mod inventory;
mod reader;

#[cfg(test)]
#[path = "embedded_tests.rs"]
mod embedded_tests;
