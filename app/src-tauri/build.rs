fn main() {
    // Without this, a changed icon leaves the old one in the program until a clean build.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
