// The native shell's entry point.
//
// The application itself lives in the library crate (`desktop_companion_lib`)
// so that the commands it registers can be unit-tested without a window
// server; this binary is the thin wrapper that starts it.
//
// On Windows a release build would otherwise open a console window behind
// the application; the attribute keeps it to the window itself.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    desktop_companion_lib::run()
}
