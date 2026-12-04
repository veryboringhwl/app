#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=../../build/windows/installer/spicetify.ico");

    winresource::WindowsResource::new()
        .set_icon("../../build/windows/installer/spicetify.ico")
        .set("FileDescription", "Spicetify")
        .set("ProductName", "Spicetify")
        .set("CompanyName", "Spicetify")
        .set("LegalCopyright", "Copyright (c) Spicetify contributors")
        .set("OriginalFilename", "spicetify.exe")
        .set("FileVersion", env!("CARGO_PKG_VERSION"))
        .set("ProductVersion", env!("CARGO_PKG_VERSION"))
        .compile()
        .expect("failed to embed Windows resources");
}

#[cfg(not(windows))]
fn main() {}
