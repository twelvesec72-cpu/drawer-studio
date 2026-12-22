//! The icon and version details Windows shows for DrawerStudio.exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/icon.ico").set("ProductName", "Drawer Studio").set("FileDescription", "Drawer Studio").set("LegalCopyright", "MIT License");
    r.compile_for("DrawerStudio").expect("the program's icon");
}
