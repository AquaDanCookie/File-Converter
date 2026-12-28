// The console program opens a terminal when started from Explorer, so Windows
// gets this second one for the app window.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod cli;
mod engine;
mod gui;
mod matrix;
mod presets;
mod probe;
mod system;
mod theme;

fn main() {
    std::process::exit(cli::main());
}
