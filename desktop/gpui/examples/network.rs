//! Writes the resources and links of a database, for the website:
//! `cargo run -p azdocs-gpui --example network -- contoso.db folder/`.
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [database, out] = args.as_slice() else {
        anyhow::bail!("usage: network <database> <folder>");
    };
    azdocs_gpui::write_network(Path::new(database), Path::new(out))
}
