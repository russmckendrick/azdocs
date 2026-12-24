use super::*;
use crate::model::Subscription;
use serde_json::json;

const SUBSCRIPTION: &str = "/subscriptions/s";

fn resource(group: &str, azure_type: &str, name: &str) -> Resource {
    let id = format!("{SUBSCRIPTION}/resourcegroups/{group}/providers/{azure_type}/{name}");
    Resource {
        display_id: id.clone(),
        id,
        name: name.to_owned(),
        azure_type: azure_type.to_owned(),
        kind: None,
        location: None,
        resource_group: Some(group.to_owned()),
        subscription_id: "s".to_owned(),
        tags: None,
        sku: None,
        identity: None,
        properties: None,
    }
}

fn finding(query: &str, severity: Severity, id: Option<&str>, detail: Value) -> Finding {
    Finding {
        query_name: query.to_owned(),
        category: "security".to_owned(),
        severity,
        resource_id: id.map(str::to_owned),
        title: format!("{query} title"),
        detail: Some(detail),
    }
}

fn analysis(
    resources: &[Resource],
    findings: &[Finding],
    recorded: &[(&str, Vec<Value>)],
) -> ReportAnalysis {
    let subscription = Subscription {
        subscription_id: "s".to_owned(),
        display_name: "Production".to_owned(),
        state: None,
        tags: None,
    };
    let mut analysis =
        ReportAnalysis::build(resources, &[subscription], &[], findings, &[], Vec::new());
    for (name, rows) in recorded {
        analysis
            .recorded_queries
            .insert((*name).to_owned(), rows.clone());
    }
    analysis
}

fn update(id: &str, package: &str) -> Finding {
    let detail = json!({ "displayName": format!("Update {package}") });
    finding(DEFENDER, Severity::High, Some(id), detail)
}

#[test]
fn unit_updates_lead_the_actions_when_they_are_most_of_what_is_high() {
    let cluster = resource("rg", "microsoft.containerservice/managedclusters", "aks");
    let inside = format!("{}/securityentitydata/namespace-a", cluster.id);
    let findings = [
        update(&inside, "openssl"),
        update(&inside, "zlib"),
        update(&inside, "openssl"),
        finding("sql_public", Severity::High, Some(&cluster.id), json!({})),
    ];

    let risk = Risk::build(&analysis(std::slice::from_ref(&cluster), &findings, &[]));

    let updates = risk.updates.as_ref().unwrap();
    assert_eq!((updates.findings, updates.packages), (3, 2));
    assert_eq!(updates.busiest, Some((cluster.id, 3)));
    // The issues are in order of name where severity and reach are equal.
    assert_eq!(risk.first, [Action::InstallUpdates, Action::Check(1)]);
}

#[test]
fn unit_actions_fall_back_to_passed_on_verdicts_when_there_is_nothing_else() {
    let findings = [finding(POLICY, Severity::Medium, Some("/x"), json!({}))];

    let risk = Risk::build(&analysis(&[], &findings, &[]));

    assert_eq!(risk.first, [Action::Check(0)]);
}

#[test]
fn unit_places_leave_out_updates_and_keep_what_is_in_no_group() {
    let vault = resource("rg", "microsoft.keyvault/vaults", "kv");
    let findings = [
        update(&vault.id, "openssl"),
        finding("a", Severity::Low, Some(&vault.id), json!({})),
        finding("b", Severity::Medium, Some(SUBSCRIPTION), json!({})),
        finding("c", Severity::Medium, None, json!({})),
    ];

    let risk = Risk::build(&analysis(&[vault], &findings, &[]));

    let places: Vec<_> = risk
        .places
        .iter()
        .map(|p| (p.group.as_ref().map(|g| g.name.as_str()), p.severities))
        .collect();
    assert_eq!(places, [(None, [0, 2, 0, 0]), (Some("rg"), [0, 0, 1, 0])]);
}

#[test]
fn unit_recommendations_take_a_policy_name_from_its_definition() {
    let row = |resource: &str| {
        finding(
            POLICY,
            Severity::Medium,
            Some(resource),
            json!({ "policyDefinitionId": "/providers/x/policydefinitions/P1" }),
        )
    };
    let findings = [row("/a"), row("/b"), row("/a")];
    let definitions = vec![json!({
        "id": "/subscriptions/s/providers/x/policyDefinitions/p1",
        "displayName": "Use private link"
    })];
    let analysis = analysis(&[], &findings, &[("policy_definitions", definitions)]);

    let found = recommendations(&analysis, &analysis.issues[0]);

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Use private link");
    assert_eq!((found[0].findings, found[0].resources.len()), (3, 2));
}

#[test]
fn unit_savings_keep_the_best_of_the_offers_that_replace_each_other() {
    let offer = |amount: f64, term: &str, sku: &str| {
        json!({
            "subscriptionId": "S", "recommendationTypeId": "r", "currency": "USD",
            "annualSavingsAmount": amount,
            "extendedProperties": {
                "reservedResourceType": "virtualmachines", "displaySKU": sku,
                "region": "uksouth", "term": term
            }
        })
    };
    let rows = vec![
        offer(211.0, "P1Y", "B2s"),
        offer(388.0, "P3Y", "B2s"),
        offer(40.0, "P1Y", "D4"),
        json!({ "subscriptionId": "S", "problem": "Review unattached disks" }),
    ];

    let risk = Risk::build(&analysis(
        &[],
        &[],
        &[("advisor_cost_recommendations", rows)],
    ));

    let kept: Vec<_> = risk
        .savings
        .iter()
        .map(|s| (s.sku.as_str(), s.yearly, s.years))
        .collect();
    assert_eq!(kept, [("B2s", 388.0, Some(3)), ("D4", 40.0, Some(1))]);
    assert_eq!(risk.offers, 3);
}

#[test]
fn unit_notices_merge_by_tracking_id_and_prefer_the_date_in_the_title() {
    let event = |subscription: &str, id: &str, title: &str| {
        json!({
            "subscriptionId": subscription, "trackingId": id, "title": title,
            "eventType": "HealthAdvisory", "endedAt": 639_474_053_000_000_000_i64,
            "impact": [{ "ImpactedService": "Key Vault" }],
            "properties": { "EventSubType": "Retirement" }
        })
    };
    let rows = vec![
        event(
            "a",
            "T1",
            "Migrate from API 2026-03-01-preview by 31 January\u{202f}2027",
        ),
        event(
            "b",
            "T1",
            "Migrate from API 2026-03-01-preview by 31 January 2027",
        ),
        event("a", "T2", "Review your workloads"),
    ];

    let risk = Risk::build(&analysis(&[], &[], &[("service_health_events", rows)]));

    assert_eq!(risk.notices.len(), 2);
    assert_eq!(risk.notices[0].date, NaiveDate::from_ymd_opt(2027, 1, 31));
    assert_eq!(risk.notices[0].subscriptions.len(), 2);
    // Microsoft writes some with a narrow space that few fonts have.
    assert_eq!(
        risk.notices[0].title,
        "Migrate from API 2026-03-01-preview by 31 January 2027"
    );
    assert_eq!(risk.notices[0].kind, NoticeKind::Retirement);
    // The day the event ends, read from its ticks.
    assert_eq!(risk.notices[1].date, NaiveDate::from_ymd_opt(2027, 6, 1));
}

#[test]
fn unit_nothing_recorded_is_no_answer_rather_than_a_zero() {
    let risk = Risk::build(&analysis(&[], &[], &[]));

    assert!(risk.score.is_none() && risk.benchmark.is_none());
    assert!(risk.policy.is_empty() && risk.plans.is_empty());
    assert_eq!(risk.policy_met(), (0, 0));
}

#[test]
fn unit_assignments_name_the_resource_behind_a_principal() {
    let mut app = resource("rg", "microsoft.web/sites", "web");
    app.identity = Some(json!({ "principalId": "P-1" }));
    let rows = vec![
        json!({ "principalId": "p-1", "principalType": "ServicePrincipal",
                "roleDefinitionId": "/providers/x/RoleDefinitions/R1", "scope": SUBSCRIPTION }),
        json!({ "principalId": "p-2", "principalType": "User",
                "roleDefinitionId": "/providers/x/RoleDefinitions/unknown", "scope": "/" }),
    ];
    let roles = vec![json!({ "id": "/subscriptions/s/x/roleDefinitions/r1", "roleName": "Owner" })];
    let recorded = [("role_assignments", rows), ("role_definitions", roles)];

    let risk = Risk::build(&analysis(&[app.clone()], &[], &recorded));

    assert_eq!(risk.assignments[0].role, "Owner");
    assert_eq!(risk.assignments[0].holder.as_deref(), Some(app.id.as_str()));
    assert_eq!(risk.assignments[1].role, "unknown");
    assert_eq!(risk.assignments[1].holder, None);
}

#[test]
fn unit_ids_defender_made_up_give_their_container_or_identity() {
    let cluster = "/x/managedclusters/aks/securityentitydata";
    let id = format!(
        "{cluster}/namespace-prd-web-toplevelworkloadkind-replicaset-pod-api-7f-container-api-app"
    );
    assert_eq!(container(&id), Some(("api-app", "prd-web")));
    assert_eq!(container("/x/managedclusters/aks"), None);

    let person = "/subscriptions/s/providers/microsoft.security/pricings/cloudposture/securityentitydata/p-1";
    assert_eq!(identity(person), Some("p-1"));
    assert_eq!(identity(&id), None);
}
