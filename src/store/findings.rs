use std::collections::HashMap;

use rusqlite::params;

use super::{Store, decode_error, json_text, parse_json};
use crate::error::StoreError;
use crate::model::{Finding, Severity};

impl Store {
    pub fn insert_findings(
        &self,
        snapshot_id: &str,
        findings: &[Finding],
    ) -> Result<(), StoreError> {
        let tx = self.conn().unchecked_transaction()?;
        {
            let mut statement = tx.prepare_cached(
                "INSERT INTO findings
                 (snapshot_id, query_name, category, severity, resource_id, title, detail)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for finding in findings {
                statement.execute(params![
                    snapshot_id,
                    finding.query_name,
                    finding.category,
                    finding.severity.as_str(),
                    finding.resource_id,
                    finding.title,
                    json_text(&finding.detail),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Findings ordered by severity (high first), then category and title.
    pub fn findings(&self, snapshot_id: &str) -> Result<Vec<Finding>, StoreError> {
        let mut statement = self.conn().prepare(
            "SELECT query_name, category, severity, resource_id, title, detail
             FROM findings WHERE snapshot_id = ?1
             ORDER BY CASE severity
                 WHEN 'high' THEN 0 WHEN 'medium' THEN 1 WHEN 'low' THEN 2 ELSE 3
             END, category, title",
        )?;
        let rows = statement.query_map([snapshot_id], |row| {
            let severity: String = row.get(2)?;
            Ok(Finding {
                query_name: row.get(0)?,
                category: row.get(1)?,
                severity: Severity::parse(&severity)
                    .ok_or_else(|| decode_error("findings.severity", severity))?,
                resource_id: row.get(3)?,
                title: row.get(4)?,
                detail: parse_json("findings.detail", row.get(5)?)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// How many findings of each severity every snapshot of the selected
    /// tenant holds, worst first. One query, so a timeline need not load them.
    pub fn severity_counts(&self) -> Result<HashMap<String, [u64; 4]>, StoreError> {
        let mut statement = self.conn().prepare(
            "SELECT f.snapshot_id, f.severity, COUNT(*)
             FROM findings f JOIN snapshots s ON s.id = f.snapshot_id
             WHERE (?1 IS NULL OR lower(s.tenant_id) = ?1)
             GROUP BY f.snapshot_id, f.severity",
        )?;
        let mut rows = statement.query([self.tenant_id.as_deref()])?;
        let mut counts = HashMap::<String, [u64; 4]>::new();
        while let Some(row) = rows.next()? {
            let severity: String = row.get(1)?;
            let severity = Severity::parse(&severity)
                .ok_or_else(|| decode_error("findings.severity", severity))?;
            counts.entry(row.get(0)?).or_default()[severity as usize] =
                row.get::<_, i64>(2)? as u64;
        }
        Ok(counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_unknown_severity_is_an_error() {
        let store = Store::open_in_memory().unwrap();
        let id = store.create_snapshot("tenant", None).unwrap().id;
        store
            .conn()
            .execute(
                "INSERT INTO findings (snapshot_id, query_name, category, severity, title)
                 VALUES (?1, 'q', 'c', 'catastrophic', 't')",
                [&id],
            )
            .unwrap();

        let error = store.findings(&id).unwrap_err().to_string();

        assert!(error.contains("findings.severity"), "{error}");
    }
    #[test]
    fn unit_severity_counts_are_kept_apart_by_snapshot_and_tenant() {
        let store = Store::open_in_memory().unwrap();
        let finding = |severity| Finding {
            query_name: "q".into(),
            category: "c".into(),
            severity,
            resource_id: None,
            title: "t".into(),
            detail: None,
        };
        let first = store.create_snapshot("Tenant", None).unwrap().id;
        let second = store.create_snapshot("tenant", None).unwrap().id;
        let other = store.create_snapshot("other", None).unwrap().id;
        store
            .insert_findings(
                &first,
                &[Severity::High, Severity::Low, Severity::Low].map(finding),
            )
            .unwrap();
        store
            .insert_findings(&other, &[finding(Severity::Info)])
            .unwrap();

        let store = store.with_tenant(Some("tenant"));
        let counts = store.severity_counts().unwrap();

        assert_eq!(counts[&first], [1, 0, 2, 0]);
        assert!(!counts.contains_key(&second), "it has no findings");
        assert!(!counts.contains_key(&other), "it is another tenant's");
    }
}
