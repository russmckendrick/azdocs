use anyhow::bail;
use chrono::Utc;

use crate::cli::SampleArgs;
use crate::labels::{Labels, fill};
use crate::sample::{Sample, collected_on, last_collected};
use crate::store::Store;

pub fn run(args: &SampleArgs, labels: &Labels) -> anyhow::Result<()> {
    let words = &labels.cli.sample;
    let path = args.path.display().to_string();
    // It could be a real estate, so there is no option to write over it.
    if args.path.exists() {
        bail!(fill(&words.exists, &[("path", &path)]));
    }
    let sample = match &args.estate {
        Some(file) => Sample::from_file(file)?,
        None => Sample::builtin()?,
    };
    for (name, azure_type) in sample.misnamed() {
        println!(
            "{}",
            fill(&words.misnamed, &[("name", &name), ("type", &azure_type)])
        );
    }
    let newest = args
        .date
        .map_or_else(|| last_collected(Utc::now()), collected_on);
    sample.write(&args.path, newest)?;

    let snapshots = Store::open_read_only(&args.path)?.list_snapshots()?;
    let resources = snapshots
        .iter()
        .max_by_key(|entry| entry.snapshot.created_at)
        .map_or(0, |entry| entry.resources);
    println!(
        "{}",
        fill(
            &words.written,
            &[
                ("company", &sample.company()),
                ("path", &path),
                ("snapshots", &snapshots.len().to_string()),
                ("resources", &resources.to_string()),
            ]
        )
    );
    // The tenant as well: a configured one would otherwise hide this estate.
    println!(
        "{}",
        fill(
            &words.next_step,
            &[("path", &path), ("tenant", &sample.tenant_id())]
        )
    );
    Ok(())
}
