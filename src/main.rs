// cargo build --release --target wasm32-unknown-unknown
mod app;
mod gui;
mod renderer;

fn main() {
    app::run();
}
