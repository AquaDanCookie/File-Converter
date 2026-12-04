mod cli;
mod engine;
mod gui;
mod matrix;
mod presets;
mod probe;
mod theme;

fn main() {
    std::process::exit(cli::main());
}
