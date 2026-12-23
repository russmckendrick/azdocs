use std::path::PathBuf;

use crate::cli::{IacArgs, IacFormat};
use crate::iac::{self, IacContext, IacExportSummary};
use crate::labels::{Labels, fill};
use crate::store::Store;

/// Default export root when no `--out` is given.
const DEFAULT_ROOT: &str = "output";

/// Generate IaC files from a stored snapshot (CLI entry point).
pub fn run(store: &Store, args: &IacArgs, labels: &Labels) -> anyhow::Result<()> {
    run_with_outputs(store, args, labels).map(|_| ())
}

/// Expand `IacFormat::All` into the concrete formats it names.
pub fn expand_formats(format: IacFormat) -> Vec<IacFormat> {
    match format {
        IacFormat::All => vec![IacFormat::Bicep, IacFormat::Terraform, IacFormat::Azcli],
        single => vec![single],
    }
}

/// Generate IaC files and return every written file path.
///
/// Used by both the CLI and the GPUI desktop background exporter.
pub fn run_with_outputs(
    store: &Store,
    args: &IacArgs,
    labels: &Labels,
) -> anyhow::Result<Vec<PathBuf>> {
    let snapshot_id = store.resolve_snapshot(&args.snapshot)?;
    let scope = args.scope();
    let ctx = IacContext::build(store, &snapshot_id, &scope)?;
    let words = &labels.cli.iac;

    if ctx.subscriptions.is_empty() {
        println!("{}", words.nothing_to_write);
        return Ok(Vec::new());
    }

    let out_root = args
        .out
        .clone()
        .unwrap_or_else(|| PathBuf::from(DEFAULT_ROOT));
    std::fs::create_dir_all(&out_root)?;

    let mut all_outputs = Vec::new();
    for format in expand_formats(args.format) {
        let summary: IacExportSummary = match format {
            IacFormat::Bicep => {
                let s = iac::bicep::write(&ctx, &out_root)?;
                let dir = out_root.join("bicep");
                println!(
                    "{}",
                    fill(
                        &words.bicep_written,
                        &[
                            ("path", &dir.display()),
                            ("files", &s.written_files.len()),
                            ("resources", &s.total_resources),
                        ]
                    )
                );
                s
            }
            IacFormat::Terraform => {
                let s = iac::terraform::write(&ctx, &out_root)?;
                let dir = out_root.join("terraform");
                println!(
                    "{}",
                    fill(
                        &words.terraform_written,
                        &[
                            ("path", &dir.display()),
                            ("files", &s.written_files.len()),
                            ("resources", &s.total_resources),
                            ("native", &s.native_resources),
                            ("fallback", &s.fallback_resources),
                        ]
                    )
                );
                s
            }
            IacFormat::Azcli => {
                let s = iac::azcli::write(&ctx, &out_root)?;
                let dir = out_root.join("azcli");
                println!(
                    "{}",
                    fill(
                        &words.azcli_written,
                        &[
                            ("path", &dir.display()),
                            ("files", &s.written_files.len()),
                            ("resources", &s.total_resources),
                            ("native", &s.native_resources),
                            ("fallback", &s.fallback_resources),
                        ]
                    )
                );
                s
            }
            IacFormat::All => unreachable!("expanded above"),
        };

        for note in &summary.notes {
            println!("{}", fill(&words.caveat_note, &[("note", note)]));
        }
        all_outputs.extend(summary.written_files);
    }

    Ok(all_outputs)
}
