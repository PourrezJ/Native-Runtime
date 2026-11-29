//! The native Linux program's first form: the game's exe mapped and bound with no crate's
//! answers behind it (`VICTORY_DRY=1` ends before any game code runs). What it logs is the
//! list of what the port still owes the game.

fn main() {
    host::run(&[])
}
