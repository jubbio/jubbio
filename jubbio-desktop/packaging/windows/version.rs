// Both build scripts compile this module in their own Cargo package.
pub fn compile() {
    let macros = [
        concat!("JUBBIO_VERSION_TEXT=\"", env!("CARGO_PKG_VERSION"), "\""),
        concat!(
            "JUBBIO_VERSION_NUMBER=",
            env!("CARGO_PKG_VERSION_MAJOR"),
            ",",
            env!("CARGO_PKG_VERSION_MINOR"),
            ",",
            env!("CARGO_PKG_VERSION_PATCH"),
            ",0"
        ),
    ];
    embed_resource::compile("app.rc", macros)
        .manifest_required()
        .expect("failed to embed Windows icon and version");
}
