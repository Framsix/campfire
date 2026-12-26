#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]
mod backup;
mod game;
mod mods;
mod net;
mod profile;
include!("control.rs");
#[cfg(test)]
mod tests;
