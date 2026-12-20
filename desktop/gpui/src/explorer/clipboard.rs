use super::*;
use azdocs::labels::Labels;

impl Explorer {
    pub(super) fn copy_selection(&self, cx: &mut App) {
        if !self.model.selection.rows.is_empty() {
            let text = selection_tsv(&self.model, words(cx));
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }
}

pub(super) fn selection_tsv(model: &Model, labels: &Labels) -> String {
    let columns = &labels.common.columns;
    let mut output = String::new();
    append_row(
        &mut output,
        [
            &columns.resource,
            &columns.resource_group,
            &columns.r#type,
            &columns.location,
            &columns.findings,
            &labels.desktop.record.relationships,
            &labels.report.markdown.id,
        ],
    );
    for &ix in model.results.visible.iter() {
        if !model.selection.rows.contains(&ix) {
            continue;
        }
        let row = &model.estate.rows[ix];
        append_row(
            &mut output,
            [
                &row.resource.name,
                &model.estate.groups[row.group].name,
                &row.kind,
                &row.location,
                &row.issues.len().to_string(),
                &row.links.len().to_string(),
                &row.resource.display_id,
            ],
        );
    }
    output
}

// Snapshot values are untrusted. Keep each field in one cell and prevent a
// spreadsheet from interpreting a name as a formula on paste.
fn append_row(out: &mut String, cells: [&str; 7]) {
    for (i, cell) in cells.into_iter().enumerate() {
        if i != 0 {
            out.push('\t');
        }
        if cell.trim_start().starts_with(['=', '+', '-', '@', '"']) {
            out.push('\'');
        }
        for ch in cell.chars() {
            out.push(if ch.is_control() { ' ' } else { ch });
        }
    }
    out.push('\n');
}

#[cfg(test)]
mod tests {
    #[test]
    fn unit_tsv_preserves_cells_when_data_has_formulas_and_line_breaks() {
        let mut text = String::new();
        super::append_row(&mut text, ["=1", " @f", "+a", "-b", "a\tb\nc", "", "2"]);
        assert_eq!(text, "'=1\t' @f\t'+a\t'-b\ta b c\t\t2\n");
    }
}
