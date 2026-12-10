fn main() {
    // Icons are embedded at compile time; without this a new one is not picked up.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
