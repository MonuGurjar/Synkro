use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let proto_root = manifest_dir.join("../../protocol/protobuf");
    let envelope_proto = proto_root.join("skp/v1/envelope.proto");

    println!("cargo:rerun-if-changed={}", proto_root.display());

    prost_build::compile_protos(&[envelope_proto], &[proto_root])?;
    Ok(())
}
