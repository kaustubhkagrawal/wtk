mod app;
mod config;
mod copy;
mod git;
mod runner;
mod template;
mod tui;

use anyhow::Result;

fn main() -> Result<()> {
    app::run()
}
