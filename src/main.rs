#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(err) = proxyswitch::app::run() {
        proxyswitch::app::show_fatal_error(&err);
    }
}
