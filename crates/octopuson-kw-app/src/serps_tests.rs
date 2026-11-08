use std::sync::atomic::{AtomicU32, Ordering};

use octopuson_core::http::testing::FakeTransport;
use octopuson_kw_store::{KeywordQuery, MetricRecord, ProjectSpec};
use octopuson_secrets::{FileBackend, Secrets};
use serde_json::json;

use super::*;
use crate::cluster::ClusterRequest;
use crate::discover::{DiscoverRequest, DiscoverySource};
use crate::settings::Method;

fn workspace() -> (tempfile::TempDir, KeywordWorkspace, i64) {
    let dir = tempfile::tempdir().unwrap();
    let secrets = Secrets::new(
        Box::new(FileBackend::new(dir.path().join("secrets.json"))),
        dir.path().join("secret-bindings.json"),
    )
    .with_environment(|_| None);
    let workspace = KeywordWorkspace::with_secrets(dir.path().to_owned(), secrets);
    let id = workspace
        .create_project(&ProjectSpec {
            name: "Kahve".to_owned(),
            country: "tr".to_owned(),
            language: "tr".to_owned(),
            engines: vec!["google".to_owned()],
            site: Some("ornek.com.tr".to_owned()),
            competitors: Vec::new(),
        })
        .unwrap()
        .id;
    let texts = ["kahve makinesi", "espresso makinesi", "çay demliği"]
        .map(str::to_owned)
        .to_vec();
    workspace.add_keywords(id, &texts, "manual", None).unwrap();
    let index = workspace.store().unwrap().key_index(id).unwrap();
    let volume = |key: &str, volume: u64| MetricRecord {
        keyword_id: index[key],
        source: "import".to_owned(),
        engine: "google".to_owned(),
        country: "tr".to_owned(),
        volume: Some(volume),
        volume_low: None,
        volume_high: None,
        cpc_usd: None,
        competition: None,
        difficulty: None,
        monthly: Vec::new(),
        fetched_at: "2026-10-18T10:00:00Z".to_owned(),
    };
    workspace
        .store()
        .unwrap()
        .put_metrics(&[
            volume("kahve makinesi", 9_000),
            volume("espresso makinesi", 5_000),
            volume("cay demligi", 1_000),
        ])
        .unwrap();
    (dir, workspace, id)
}

fn serper(links: &[&str]) -> String {
    json!({
        "organic": links
            .iter()
            .enumerate()
            .map(|(index, link)| json!({"title": link, "link": format!("https://{link}"), "position": index + 1}))
            .collect::<Vec<_>>(),
        "peopleAlsoAsk": [{"question": "Hangi kahve makinesi?"}],
        "relatedSearches": [{"query": "kahve makinesi fiyat"}],
        "credits": 1
    })
    .to_string()
}

fn quiet() -> RunControl<'static> {
    RunControl {
        cancelled: &|| false,
        progress: &|_| {},
        sleep: &|_| {},
    }
}

#[test]
fn fetches_result_pages_through_the_chain_and_reuses_fresh_ones() {
    let (_dir, workspace, id) = workspace();
    let estimate = workspace
        .estimate_serps(id, &SerpRequest::default())
        .unwrap();
    assert_eq!(estimate.keywords, 3);
    assert_eq!(estimate.provider, None);
    assert_eq!(estimate.skipped.len(), 3);

    workspace
        .set_key("serper", "api_key", "serper-key-1")
        .unwrap();
    let estimate = workspace
        .estimate_serps(id, &SerpRequest::default())
        .unwrap();
    assert_eq!(estimate.provider.as_deref(), Some("serper"));
    assert!(estimate.cost_usd > 0.0);

    let shared = [
        "a.com/1",
        "b.com/1",
        "c.com/1",
        "ornek.com.tr/kahve-makinesi",
    ];
    let transport = FakeTransport::new()
        .reply(200, serper(&shared))
        .reply(200, serper(&shared))
        .reply(200, serper(&["t.com/1", "u.com/1"]));
    let outcome = workspace
        .fetch_serps_with(id, &SerpRequest::default(), &transport, &quiet())
        .unwrap();
    assert_eq!(outcome.run.status, RunStatus::Done);
    assert_eq!(outcome.run.found, 3);
    assert_eq!(outcome.site_pages, 2);
    assert!(
        transport.requests()[0]
            .headers
            .contains(&("X-API-KEY".to_owned(), "serper-key-1".to_owned()))
    );
    let store = workspace.store().unwrap();
    let machine = store.key_index(id).unwrap()["kahve makinesi"];
    let page = store.serp(machine, "google", "desktop").unwrap().unwrap();
    assert_eq!(page.urls.len(), 4);
    assert_eq!(page.questions, ["Hangi kahve makinesi?"]);
    assert_eq!(page.related, ["kahve makinesi fiyat"]);
    assert_eq!(store.usage().unwrap()[0].provider, "serper");
    drop(store);

    let again = workspace
        .estimate_serps(id, &SerpRequest::default())
        .unwrap();
    assert_eq!((again.keywords, again.cached), (0, 3));
    assert!(matches!(
        workspace.fetch_serps_with(id, &SerpRequest::default(), &transport, &quiet()),
        Err(KwAppError::Invalid(_))
    ));
    let top = SerpRequest {
        top: Some(1),
        refresh: true,
        ..SerpRequest::default()
    };
    assert_eq!(workspace.estimate_serps(id, &top).unwrap().keywords, 1);

    // The result pages verify the clusters, and mapping finds the site's page.
    let outcome = workspace
        .cluster(
            id,
            &ClusterRequest {
                method: Method::Serp,
                ..ClusterRequest::default()
            },
        )
        .unwrap();
    assert_eq!(outcome.clustering.clusters, 2);
    let store = workspace.store().unwrap();
    let clusters = store.cluster_records(outcome.clustering.id).unwrap();
    assert_eq!(
        clusters[0].target_url.as_deref(),
        Some("https://ornek.com.tr/kahve-makinesi")
    );
    assert!(clusters[1].gap);
    drop(store);
    let remapped = workspace.remap(id).unwrap();
    assert_eq!(remapped.clusters, 2);
}

/// A project whose three keywords have result pages: two sharing four results, one apart.
fn fetched() -> (tempfile::TempDir, KeywordWorkspace, i64) {
    let (dir, workspace, id) = workspace();
    workspace
        .set_key("serper", "api_key", "serper-key-1")
        .unwrap();
    let shared = [
        "a.com/1",
        "b.com/1",
        "c.com/1",
        "ornek.com.tr/kahve-makinesi",
    ];
    let transport = FakeTransport::new()
        .reply(200, serper(&shared))
        .reply(200, serper(&shared))
        .reply(200, serper(&["t.com/1", "u.com/1"]));
    workspace
        .fetch_serps_with(id, &SerpRequest::default(), &transport, &quiet())
        .unwrap();
    workspace
        .cluster(
            id,
            &ClusterRequest {
                method: Method::Serp,
                ..ClusterRequest::default()
            },
        )
        .unwrap();
    (dir, workspace, id)
}

#[test]
fn manual_placements_survive_a_new_clustering() {
    let (_dir, workspace, id) = fetched();
    // The tea pot moved to the machines by hand: one cluster, kept on the next clustering.
    let ids = workspace.store().unwrap().key_index(id).unwrap();
    let placed = workspace
        .place_keywords(id, &[ids["cay demligi"]], ids["kahve makinesi"])
        .unwrap();
    assert_eq!(placed.clusters, 1);
    let again = workspace
        .cluster(
            id,
            &ClusterRequest {
                method: Method::Serp,
                ..ClusterRequest::default()
            },
        )
        .unwrap();
    assert_eq!(again.clustering.clusters, 1);
    assert_eq!(again.placed, 1);
    // A split: the espresso machine leads a cluster of its own.
    let split = workspace
        .place_keywords(id, &[ids["espresso makinesi"]], ids["espresso makinesi"])
        .unwrap();
    assert_eq!(split.clusters, 2);
    workspace
        .unplace_keywords(id, &[ids["cay demligi"], ids["espresso makinesi"]])
        .unwrap();
    assert_eq!(workspace.store().unwrap().pins(id).unwrap(), Vec::new());
}

#[test]
fn stops_when_every_provider_fails() {
    let (_dir, workspace, id) = workspace();
    workspace
        .set_key("serper", "api_key", "serper-key-1")
        .unwrap();
    let transport = FakeTransport::new()
        .reply(401, r#"{"message":"Unauthorized."}"#)
        .reply(401, r#"{"message":"Unauthorized."}"#)
        .reply(401, r#"{"message":"Unauthorized."}"#);
    let outcome = workspace
        .fetch_serps_with(id, &SerpRequest::default(), &transport, &quiet())
        .unwrap();
    assert_eq!(outcome.run.status, RunStatus::Failed);
    assert_eq!(outcome.run.found, 0);
    assert_eq!(transport.requests().len(), 3);
    let rows = workspace
        .keywords(id, &KeywordQuery::default())
        .unwrap()
        .rows;
    assert!(rows.iter().all(|row| !row.serp));
}

#[test]
fn free_suggestions_are_off_until_accepted_and_paced_when_on() {
    let (_dir, workspace, id) = workspace();
    let request = DiscoverRequest {
        seeds: vec!["kahve".to_owned()],
        sources: vec![DiscoverySource::GoogleSuggest],
        expansions: vec![octopuson_keywords::Expansion::Commercial],
        ..DiscoverRequest::default()
    };
    let estimate = workspace.estimate_discovery(id, &request).unwrap();
    assert!(
        estimate.sources[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("off")
    );

    let mut settings = workspace.settings().unwrap();
    settings.suggest.google = true;
    settings.suggest.accepted_at = Some("2026-10-18T10:00:00Z".to_owned());
    workspace.save_settings(&settings).unwrap();
    let transport = FakeTransport::new()
        .reply(200, r#"["kahve",["kahve falı","kahve makinesi"]]"#)
        .reply(429, "");
    let pauses = AtomicU32::new(0);
    let control = RunControl {
        cancelled: &|| false,
        progress: &|_| {},
        sleep: &|pause| {
            assert!(pause.as_millis() >= 2_000);
            pauses.fetch_add(1, Ordering::SeqCst);
        },
    };
    let outcome = workspace
        .discover_with(id, &request, &transport, &control)
        .unwrap();
    assert_eq!(outcome.run.status, RunStatus::Partial);
    assert_eq!(outcome.added.added, 1);
    assert_eq!(transport.requests().len(), 2);
    assert!(pauses.load(Ordering::SeqCst) >= 1);
    // Refused today: not asked again until tomorrow.
    let estimate = workspace.estimate_discovery(id, &request).unwrap();
    let reason = estimate.sources[0].reason.clone().unwrap_or_default();
    assert!(reason.contains("tomorrow"), "{reason}");
}
