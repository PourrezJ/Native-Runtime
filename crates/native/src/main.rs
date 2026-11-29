//! The native Linux program. Nothing lives here: it hands to `host` the import table of every
//! crate that builds for Linux so far (the Windows program, `app`, hands all of them).

fn main() {
    host::run(&[mem::exports(), sys::exports(), gfx::exports(), stream::exports(), rt::exports()])
}
