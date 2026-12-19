use naga::{
    back::msl,
    valid::{Capabilities, ValidationFlags, Validator},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let shader = "src/shell/maps/atlas/districts/cloud.wgsl";
    println!("cargo:rerun-if-changed={shader}");
    let source = std::fs::read_to_string(shader)?;
    let module = naga::front::wgsl::parse_str(&source).map_err(|e| e.emit_to_string(&source))?;
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module)?;

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let mut opts = msl::Options {
            lang_version: (2, 2),
            fake_missing_bindings: false,
            ..Default::default()
        };
        for name in ["project", "shade"] {
            let mut b = msl::EntryPointResources::default();
            b.resources.insert(
                naga::ResourceBinding {
                    group: 0,
                    binding: 0,
                },
                msl::BindTarget {
                    buffer: Some(1),
                    ..Default::default()
                },
            );
            opts.per_entry_point_map.insert(name.into(), b);
        }
        let (text, translation) = msl::write_string(&module, &info, &opts, &Default::default())?;
        for name in translation.entry_point_names {
            name?;
        }
        std::fs::write(
            std::path::PathBuf::from(std::env::var("OUT_DIR")?).join("scene.metal"),
            text,
        )?;
        let source = "src/shell/maps/atlas/districts/surface.m";
        println!("cargo:rerun-if-changed={source}");
        cc::Build::new()
            .file(source)
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("district_surface");
        for framework in ["Foundation", "Metal", "CoreVideo"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    Ok(())
}
