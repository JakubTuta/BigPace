fn main() {
    // npm builds the screens. An empty folder is enough for `cargo test` on a PC without them.
    std::fs::create_dir_all("../ui/dist").expect("could not create ui/dist");
    tauri_build::build();
}
