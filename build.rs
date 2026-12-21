fn main() {
    // tauri-build embeds icons/icon.ico into the exe's Windows resource, but it does
    // not watch the file itself: without this line a rebuilt exe kept the old icon.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build();
}
