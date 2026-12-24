fn main() {
    // `include_dir!` does not notice files added to the templates.
    println!("cargo:rerun-if-changed=templates/web");
    tauri_build::build()
}
