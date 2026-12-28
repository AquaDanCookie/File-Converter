fn main() {
    println!("cargo:rerun-if-changed=assets/fileconverter.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/fileconverter.ico")
            .set("ProductName", "File Converter")
            .set("FileDescription", "File Converter");
        resource.compile().expect("could not add the Windows icon");
    }
}
