#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]
mod backup;
mod configs;
mod migrate;
mod report;
mod game;
mod mods;
mod net;
mod profile;
mod runtime;
mod update;
include!("control.rs");
#[cfg(test)]
mod tests;
