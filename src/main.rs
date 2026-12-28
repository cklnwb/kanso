#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[macro_use]
mod lang;
mod books;
mod favicon;
mod keys;
mod layout;
mod search;
mod secure;
mod store;
mod video;

#[cfg(windows)]
mod address;
#[cfg(windows)]
mod browser;
#[cfg(windows)]
mod downloads;
#[cfg(windows)]
mod drawer;
#[cfg(windows)]
mod groups;
mod icons;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod ext;
#[cfg(windows)]
mod hyper;
#[cfg(windows)]
mod maker;
#[cfg(windows)]
mod menu;
#[cfg(windows)]
mod news;
#[cfg(windows)]
mod notify;
#[cfg(windows)]
mod palette;
#[cfg(windows)]
mod picker;
#[cfg(windows)]
mod float;
#[cfg(windows)]
mod popup;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod setup;
#[cfg(windows)]
mod shelf;
#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod translate;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod theme;
#[cfg(windows)]
mod vault;
#[cfg(windows)]
mod web;
mod webstore;

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Kanso runs on Windows only");
}
