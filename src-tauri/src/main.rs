// Evita la consola adicional en Windows en las builds de producción.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    astra_app::run();
}
