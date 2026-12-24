mod common;

use azdocs::cli::{Cli, Command, PrintedReport, ReportArgs, ReportFormat};
use azdocs::commands::report::run_selected_with_progress;
use azdocs::config::Config;
use azdocs::store::Store;
use clap::Parser;

fn parsed(arguments: &[&str]) -> ReportArgs {
    let line = ["azdocs", "report"].iter().chain(arguments);
    let Command::Report(args) = Cli::parse_from(line).command else {
        panic!("expected report command");
    };
    args
}

#[test]
fn unit_cli_prints_both_reports_as_an_overview_unless_told_otherwise() {
    let args = parsed(&["--format", "pdf"]);
    assert_eq!(args.report, PrintedReport::Full);
    assert!(!args.everything);

    let args = parsed(&["--report", "findings", "--everything"]);
    assert_eq!(args.report, PrintedReport::Findings);
    assert!(args.everything);
}

#[test]
fn unit_cli_still_takes_the_old_name_for_everything() {
    assert!(parsed(&["--include-reference"]).everything);
}

#[test]
fn unit_receipts_name_one_file_for_each_report_and_depth() {
    let store = Store::open_in_memory().unwrap();
    let snapshot = common::seed_estate(&store);
    let recorded_runs = store.query_runs(&snapshot).unwrap();
    assert!(recorded_runs.iter().any(|run| run.provenance.is_some()));
    for (report, everything, name) in [
        (PrintedReport::Full, false, "report.docx"),
        (PrintedReport::Full, true, "report-full.docx"),
        (PrintedReport::Findings, false, "findings-report.docx"),
        (
            PrintedReport::Infrastructure,
            true,
            "infrastructure-report-full.docx",
        ),
    ] {
        let out = tempfile::tempdir().unwrap();
        let args = ReportArgs {
            report,
            everything,
            snapshot: snapshot.clone(),
            format: ReportFormat::Docx,
            theme: None,
            out: Some(out.path().into()),
            subscription: None,
            resource_group: None,
            severity: None,
        };
        let mut started = Vec::new();
        let outputs = run_selected_with_progress(
            &Config::default(),
            None,
            &store,
            &args,
            &[ReportFormat::Docx, ReportFormat::Csv],
            |path| {
                assert!(!path.exists(), "progress must precede artifact generation");
                started.push(path.to_path_buf());
            },
        )
        .unwrap();

        assert_eq!(started, outputs, "every file needs its own progress phase");
        assert_eq!(outputs.len(), 3);
        assert!(outputs.iter().all(|path| path.is_file()));
        assert!(out.path().join(name).exists(), "{name}");
        assert!(!out.path().join("query-provenance.json").exists());
        assert_eq!(store.query_runs(&snapshot).unwrap(), recorded_runs);
    }
}
