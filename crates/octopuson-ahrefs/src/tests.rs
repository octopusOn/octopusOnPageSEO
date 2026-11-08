use octopuson_core::Date;
use octopuson_core::http::testing::FakeTransport;
use octopuson_dataforseo::Market;
use octopuson_dataforseo::backlinks::{BacklinkQuery, LinkStatus};
use octopuson_dataforseo::query::{Direction, Filter, ListQuery, Op, Order};
use octopuson_dataforseo::site::{Change, KeywordSet};
use serde_json::{Value, json};

use super::*;

const KEY: &str = "ahrefs-test-key-0123";

fn market() -> Market {
    Market::new("TR", "tr")
}

fn day() -> Date {
    Date::from_ymd(2026, 10, 24).unwrap()
}

fn client(transport: &FakeTransport) -> Client<'_> {
    Client::new(transport, KEY).unwrap().on(day())
}

fn query_of(url: &str) -> Vec<(String, String)> {
    let (_, query) = url.split_once('?').unwrap();
    query
        .split('&')
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap();
            (name.to_owned(), decode(value))
        })
        .collect()
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            out.push(u8::from_str_radix(&text[index + 1..index + 3], 16).unwrap());
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn param(url: &str, name: &str) -> Option<String> {
    query_of(url)
        .into_iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

#[test]
fn a_key_must_be_given_without_spaces() {
    let transport = FakeTransport::new();
    for invalid in ["", "   ", "two words"] {
        assert!(matches!(
            Client::new(&transport, invalid),
            Err(AhrefsError::Config(_))
        ));
    }
    assert!(Client::new(&transport, " abc123 ").is_ok());
}

#[test]
fn asks_with_a_bearer_key_writes_relative_dates_and_reads_the_units() {
    let transport = FakeTransport::new().reply_with_headers(
        200,
        vec![
            ("x-api-units-cost-total", "60"),
            ("x-api-units-cost-total-actual", "50"),
        ],
        json!({ "keywords": [] }).to_string(),
    );
    let task = site::organic_keywords_task(
        "https://www.Example.com/blog",
        &market(),
        25,
        KeywordSet::Organic,
    )
    .unwrap();
    let answer = client(&transport)
        .get(site::ORGANIC_KEYWORDS.endpoint, &task)
        .unwrap();

    let request = &transport.requests()[0];
    assert!(
        request
            .url
            .starts_with("https://api.ahrefs.com/v3/site-explorer/organic-keywords?")
    );
    let authorization = request
        .headers
        .iter()
        .find(|(name, _)| name == "Authorization")
        .map(|(_, value)| value.clone())
        .unwrap();
    assert_eq!(authorization, format!("Bearer {KEY}"));
    assert!(!request.url.contains(KEY));
    assert_eq!(
        param(&request.url, "target").as_deref(),
        Some("example.com")
    );
    assert_eq!(param(&request.url, "mode").as_deref(), Some("subdomains"));
    assert_eq!(param(&request.url, "country").as_deref(), Some("tr"));
    assert_eq!(param(&request.url, "date").as_deref(), Some("2026-10-24"));
    assert_eq!(
        param(&request.url, "date_compared").as_deref(),
        Some("2026-09-24")
    );
    assert_eq!(param(&request.url, "limit").as_deref(), Some("25"));
    assert_eq!(
        param(&request.url, "order_by").as_deref(),
        Some("sum_traffic:desc")
    );
    assert_eq!(param(&request.url, "output").as_deref(), Some("json"));
    let filter: Value = serde_json::from_str(&param(&request.url, "where").unwrap()).unwrap();
    assert_eq!(filter, json!({ "field": "status", "is": ["neq", "right"] }));
    assert_eq!(
        param(&request.url, "select").unwrap(),
        site::ORGANIC_KEYWORDS.select()
    );

    assert_eq!(answer.units, Some(50));
    assert!((answer.cost_usd(0.65) - 0.0325).abs() < 1e-9);
    assert_eq!(answer.charged_usd, None);
    // The kept task does not hold today's date, so it finds the same answer tomorrow.
    assert_eq!(task["date"], json!("today"));
}

#[test]
fn relative_dates_must_be_readable() {
    let transport = FakeTransport::new();
    let client = client(&transport);
    assert!(
        client
            .url("site-explorer/metrics", &json!({ "date": "today-x" }))
            .is_err()
    );
    assert!(
        client
            .url("site-explorer/metrics", &json!({ "date": "yesterday" }))
            .is_err()
    );
    let url = client
        .url(
            "site-explorer/metrics",
            &json!({ "date_from": "2025-01-01", "target": "a b" }),
        )
        .unwrap();
    assert_eq!(param(&url, "date_from").as_deref(), Some("2025-01-01"));
    assert!(url.contains("target=a%20b"));
    assert!(client.url("site-explorer/metrics", &json!([1])).is_err());
}

#[test]
fn errors_are_told_apart_and_never_show_the_key() {
    type Case = (u16, String, fn(&AhrefsError) -> bool);
    let cases: Vec<Case> = vec![
        (
            401,
            json!({ "error": format!("invalid key {KEY}") }).to_string(),
            |error| matches!(error, AhrefsError::Auth(message) if !message.contains(KEY)),
        ),
        (
            403,
            json!({ "error": "API units limit reached" }).to_string(),
            |error| matches!(error, AhrefsError::Quota(_)),
        ),
        (
            403,
            json!({ "error": "Your plan has no API access" }).to_string(),
            |error| matches!(error, AhrefsError::Auth(_)),
        ),
        (500, "oops".to_owned(), |error| {
            matches!(error, AhrefsError::Unavailable(_))
        }),
        (
            400,
            json!({ "error": "unknown column foo" }).to_string(),
            |error| matches!(error, AhrefsError::Rejected(message) if message.contains("unknown column")),
        ),
        (200, json!({ "error": "bad filter" }).to_string(), |error| {
            matches!(error, AhrefsError::Rejected(_))
        }),
        (200, "not json".to_owned(), |error| {
            matches!(error, AhrefsError::Invalid(_))
        }),
    ];
    for (status, body, expected) in cases {
        let transport = FakeTransport::new().reply(status, body.clone());
        let error = client(&transport)
            .get(site::METRICS.endpoint, &json!({ "target": "example.com" }))
            .unwrap_err();
        assert!(expected(&error), "{status} {body}: {error:?}");
    }
    let transport = FakeTransport::new().reply_with_headers(429, vec![("retry-after", "30")], "");
    let error = client(&transport)
        .get(site::METRICS.endpoint, &json!({}))
        .unwrap_err();
    assert_eq!(
        error,
        AhrefsError::RateLimited {
            retry_after: Some(30)
        }
    );
}

#[test]
fn units_count_every_column_once_and_never_less_than_fifty() {
    assert_eq!(site::ORGANIC_KEYWORDS.units_per_row(&[]), 41);
    assert_eq!(site::ORGANIC_KEYWORDS.units(100, &[]), 4_100);
    assert_eq!(site::ORGANIC_KEYWORDS.units(1, &[]), BASE_UNITS);
    assert_eq!(site::METRICS.units(1, &[]), BASE_UNITS);
    // A sorted-by column already asked for costs nothing more; another one does.
    assert_eq!(
        site::ORGANIC_KEYWORDS.units_per_row(&[column("volume", 10), column("words", 1)]),
        42
    );
    assert!((units_usd(4_100, 0.65) - 2.665).abs() < 1e-9);
}

#[test]
fn free_test_targets_and_keywords_are_known() {
    assert!(is_free_target("https://www.ahrefs.com/blog/"));
    assert!(is_free_target("help.yep.com"));
    assert!(!is_free_target("notahrefs.com"));
    assert!(is_free_keywords(&["Ahrefs".to_owned(), "yep".to_owned()]));
    assert!(!is_free_keywords(&["ahrefs".to_owned(), "seo".to_owned()]));
    assert!(!is_free_keywords(&[]));
}

#[test]
fn reads_a_domain_overview_with_its_position_bands() {
    let metrics = vec![json!({ "metrics": {
        "org_keywords": 3_052, "org_keywords_1_3": 240, "org_traffic": 4_256,
        "org_cost": 2_131_090, "paid_keywords": 4, "paid_pages": 2, "paid_traffic": 30,
        "paid_cost": 1_250
    }})];
    let positions = vec![json!({ "keywords": [
        { "date": "2026-09-01", "top3": 230, "top4_10": 400, "top11_20": 500, "top21_50": 900, "top51_plus": 1_000 },
        { "date": "2026-10-01", "top3": 240, "top4_10": 410, "top11_20": 520, "top21_50": 880, "top51_plus": 1_002 }
    ]})];
    let overview = site::overview_from_results("www.Example.com", &metrics, &positions);
    assert_eq!(overview.target, "example.com");
    assert_eq!(overview.organic.keywords, 3_052);
    assert!((overview.organic.traffic - 4_256.0).abs() < 1e-9);
    assert!((overview.organic.traffic_value_usd - 21_310.9).abs() < 1e-9);
    assert_eq!(overview.organic.pos_1, 0);
    assert_eq!(overview.organic.pos_2_3, 240);
    assert_eq!(overview.organic.pos_4_10, 410);
    assert_eq!(overview.organic.pos_11_20, 520);
    assert_eq!(overview.organic.pos_21_100, 1_882);
    assert_eq!(overview.paid.keywords, 4);
    assert!((overview.paid.traffic_value_usd - 12.5).abs() < 1e-9);

    let only_metrics = site::overview_from_results("example.com", &metrics, &[]);
    assert_eq!(only_metrics.organic.pos_2_3, 240);
    assert_eq!(only_metrics.organic.pos_4_10, 0);

    let task = site::keywords_history_task("example.com", &market(), 1).unwrap();
    assert_eq!(task["date_from"], json!("today-31"));
    assert_eq!(task["history_grouping"], json!("monthly"));
}

#[test]
fn reads_a_domain_history_month_by_month() {
    let traffic = vec![json!({ "metrics": [
        { "date": "2026-10-01T00:00:00Z", "org_traffic": 1_200, "org_cost": 50_000, "paid_traffic": 10, "paid_cost": 300 },
        { "date": "2026-09-01T00:00:00Z", "org_traffic": 1_000, "org_cost": 40_000, "paid_traffic": 0, "paid_cost": 0 }
    ]})];
    let positions = vec![json!({ "keywords": [
        { "date": "2026-09-01", "top3": 10, "top4_10": 20, "top11_20": 30, "top21_50": 40, "top51_plus": 50 }
    ]})];
    let points = site::history_from_results(&traffic, &positions);
    assert_eq!(points.len(), 2);
    assert_eq!((points[0].year, points[0].month), (2026, 9));
    assert_eq!(points[0].organic.keywords, 150);
    assert_eq!(points[0].organic.pos_21_100, 90);
    assert!((points[0].organic.traffic_value_usd - 400.0).abs() < 1e-9);
    assert_eq!((points[1].year, points[1].month), (2026, 10));
    assert!((points[1].organic.traffic - 1_200.0).abs() < 1e-9);
    assert_eq!(points[1].organic.keywords, 0);
    assert!((points[1].paid.traffic_value_usd - 3.0).abs() < 1e-9);
}

#[test]
fn reads_ranked_keywords_with_their_changes() {
    let result = vec![json!({ "keywords": [
        { "keyword": "seo tools", "best_position": 3, "best_position_prev": 5,
          "best_position_url": "https://example.com/tools", "volume": 1_000,
          "keyword_difficulty": 42, "cpc": 250, "sum_traffic": 120,
          "serp_features": ["snippet", "question", "image_th", "question"],
          "is_informational": false, "is_navigational": false, "is_commercial": true,
          "is_transactional": true, "status": "both" },
        { "keyword": "new one", "best_position": 9, "best_position_prev": null, "status": "left",
          "sum_traffic": 0 },
        { "keyword": "falling", "best_position": 12, "best_position_prev": 4, "status": "both" },
        { "keyword": "steady", "best_position": 7, "best_position_prev": 7, "status": "both" },
        { "keyword": "  " }
    ]})];
    let ranked = site::ranked_keywords_from_result(&result);
    assert_eq!(ranked.total, 4);
    let first = &ranked.keywords[0];
    assert_eq!(first.position, Some(3));
    assert_eq!(first.previous_position, Some(5));
    assert_eq!(first.change, Change::Up);
    assert_eq!(first.cpc, Some(2.5));
    assert!((first.traffic_value_usd - 300.0).abs() < 1e-9);
    assert_eq!(first.intent.as_deref(), Some("transactional"));
    assert_eq!(first.difficulty, Some(42));
    assert_eq!(
        first.serp_features,
        vec!["featured_snippet".to_owned(), "people_also_ask".to_owned()]
    );
    assert_eq!(ranked.keywords[1].change, Change::New);
    assert_eq!(ranked.keywords[2].change, Change::Down);
    assert_eq!(ranked.keywords[3].change, Change::Same);

    let lost =
        site::organic_keywords_task("example.com", &market(), 5_000, KeywordSet::Lost).unwrap();
    assert_eq!(
        lost["where"],
        json!({ "field": "status", "is": ["eq", "right"] })
    );
    assert_eq!(lost["order_by"], json!("volume:desc"));
    assert_eq!(lost["limit"], json!(MAX_ROWS));
    assert!(matches!(
        site::organic_keywords_task("example.com", &market(), 10, KeywordSet::Paid),
        Err(AhrefsError::Unsupported(_))
    ));
    assert!(matches!(
        site::organic_keywords_task(" ", &market(), 10, KeywordSet::Organic),
        Err(AhrefsError::Config(_))
    ));
}

#[test]
fn reads_pages_and_competitors() {
    let pages = site::pages_from_result(&[json!({ "pages": [
        { "url": "https://example.com/", "sum_traffic": 900, "keywords": 40, "value": 12_345 },
        { "url": null, "sum_traffic": 1 }
    ]})]);
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].organic.keywords, 40);
    assert!((pages[0].organic.traffic_value_usd - 123.45).abs() < 1e-9);

    let competitors = site::competitors_from_result(
        "example.com",
        &[json!({ "competitors": [
            { "competitor_domain": "www.example.com", "keywords_common": 999 },
            { "competitor_domain": "rival.com", "keywords_common": 300, "keywords_competitor": 700,
              "traffic": 5_000, "value": 100_000 }
        ]})],
    );
    assert_eq!(competitors.len(), 1);
    assert_eq!(competitors[0].domain, "rival.com");
    assert_eq!(competitors[0].shared_keywords, 300);
    assert_eq!(competitors[0].keywords, 1_000);
    assert!((competitors[0].traffic_value_usd - 1_000.0).abs() < 1e-9);
    let task = site::competitors_task("example.com", &market(), 50).unwrap();
    assert_eq!(task["order_by"], json!("keywords_common:desc"));
}

#[test]
fn reads_keyword_lists_and_result_pages() {
    let list = keywords::keyword_list_from_result(&[json!({ "keywords": [
        { "keyword": "seo", "volume": 50_000, "cpc": 410, "difficulty": 88,
          "intents": { "informational": true, "navigational": false, "commercial": true,
                       "transactional": false, "branded": false, "local": false },
          "serp_features": ["ai_overview", "video"] },
        { "keyword": "" }
    ]})]);
    assert_eq!(list.total, 1);
    let seo = &list.keywords[0];
    assert_eq!(seo.cpc, Some(4.1));
    assert_eq!(seo.difficulty, Some(88));
    assert_eq!(seo.intent.as_deref(), Some("commercial"));
    assert_eq!(seo.other_intents, vec!["informational".to_owned()]);
    assert_eq!(
        seo.serp_features,
        vec!["ai_overview".to_owned(), "video".to_owned()]
    );

    let task = keywords::overview_task(
        &[
            "SEO".to_owned(),
            "seo".to_owned(),
            "a,b".to_owned(),
            "rank".to_owned(),
        ],
        &market(),
    )
    .unwrap();
    assert_eq!(task["keywords"], json!("seo,rank"));
    assert_eq!(task["limit"], json!(2));
    assert!(keywords::overview_task(&[" ".to_owned()], &market()).is_err());
    let questions =
        keywords::matching_task("seo", &market(), keywords::Matching::Questions, 100).unwrap();
    assert_eq!(questions["terms"], json!("questions"));
    let phrase =
        keywords::matching_task("seo", &market(), keywords::Matching::Phrase, 100).unwrap();
    assert_eq!(phrase["match_mode"], json!("phrase"));

    let page = keywords::serp_from_result(
        "seo",
        &[json!({ "positions": [
            { "position": 2, "type": ["organic"], "url": "https://www.Moz.com/learn", "title": "Moz" },
            { "position": 1, "type": ["snippet"], "url": "https://ahrefs.com/seo", "title": "Ahrefs" },
            { "position": 3, "type": ["organic", "sitelink"], "url": "https://ahrefs.com/", "title": "Home" }
        ]})],
    );
    assert_eq!(page.organic.len(), 2);
    assert_eq!(page.organic[0].domain.as_deref(), Some("www.moz.com"));
    assert_eq!(page.organic[0].rank, Some(1));
    assert_eq!(page.organic[0].absolute, Some(2));
    assert_eq!(page.organic[1].rank, Some(2));
    assert_eq!(page.other.len(), 1);
    assert_eq!(page.other[0].kind, "featured_snippet");
    assert_eq!(
        page.features,
        vec!["featured_snippet".to_owned(), "sitelinks".to_owned()]
    );
}

#[test]
fn reads_link_profiles_and_lists() {
    let summary = backlinks::summary_from_results(
        "example.com",
        &[
            json!({ "metrics": { "live": 12_000, "all_time": 30_000, "live_refdomains": 800, "all_time_refdomains": 2_000 } }),
        ],
        &[json!({ "domain_rating": { "domain_rating": 71.6, "ahrefs_rank": 12_345 } })],
    );
    assert_eq!(summary.rank, Some(72));
    assert_eq!(summary.backlinks, 12_000);
    assert_eq!(summary.referring_domains, 800);

    let links = backlinks::backlinks_from_result(&[json!({ "backlinks": [
        { "url_from": "https://blog.site.org/post", "name_source": "blog.site.org",
          "url_to": "https://example.com/", "anchor": "example", "is_dofollow": true,
          "url_rating_source": 33.2, "domain_rating_source": 55.0, "is_new": true,
          "ip_source": "1.2.3.4", "links_external": 12, "first_seen": "2026-01-02T00:00:00Z" }
    ]})]);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].tld.as_deref(), Some("org"));
    assert_eq!(links[0].page_rank, Some(33));
    assert_eq!(links[0].domain_rank, Some(55));
    assert!(links[0].dofollow && links[0].is_new && !links[0].is_lost);
    assert_eq!(links[0].page_external_links, Some(12));

    let domains = backlinks::referring_domains_from_result(&[json!({ "refdomains": [
        { "domain": "site.org", "domain_rating": 55, "links_to_target": 3, "dofollow_links": 0 }
    ]})]);
    assert!(domains[0].nofollow_only);
    assert_eq!(domains[0].backlinks, 3);

    let anchors = backlinks::anchors_from_result(&[json!({ "anchors": [
        { "anchor": "", "links_to_target": 5, "refdomains": 2 },
        { "anchor": "Example", "links_to_target": 9, "refdomains": 4 }
    ]})]);
    assert_eq!(anchors.len(), 2);
    assert_eq!(anchors[1].referring_domains, 4);

    let history = backlinks::history_from_results(
        &[
            json!({ "refdomains": [ { "date": "2026-09-01", "refdomains": 700 }, { "date": "2026-10-01", "refdomains": 800 } ] }),
        ],
        &[json!({ "domain_ratings": [ { "date": "2026-10-01", "domain_rating": 70.4 } ] })],
    );
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].month, "2026-09");
    assert_eq!(history[0].rank, None);
    assert_eq!(history[1].referring_domains, 800);
    assert_eq!(history[1].rank, Some(70));
}

#[test]
fn backlink_lists_are_asked_by_status() {
    let page = backlinks::target_task("https://example.com/page").unwrap();
    assert_eq!(page["mode"], json!("exact"));
    let lost = backlinks::backlinks_task(
        "example.com",
        BacklinkQuery {
            status: LinkStatus::Lost,
            dofollow_only: true,
            one_per_domain: true,
        },
        100,
    )
    .unwrap();
    assert_eq!(lost["history"], json!("all_time"));
    assert_eq!(lost["aggregation"], json!("1_per_domain"));
    assert_eq!(
        lost["where"],
        json!({ "and": [
            { "field": "is_lost", "is": ["eq", true] },
            { "field": "is_dofollow", "is": ["eq", true] }
        ] })
    );
    let live = backlinks::backlinks_task("example.com", BacklinkQuery::default(), 100).unwrap();
    assert_eq!(live["history"], json!("live"));
    assert!(live.get("where").is_none());
    assert!(matches!(
        backlinks::backlinks_task(
            "example.com",
            BacklinkQuery {
                status: LinkStatus::Broken,
                ..BacklinkQuery::default()
            },
            10
        ),
        Err(AhrefsError::Unsupported(_))
    ));
}

#[test]
#[allow(clippy::too_many_lines)] // one query through every kind of field
fn list_queries_become_where_and_order_by() {
    let mut task =
        site::organic_keywords_task("example.com", &market(), 100, KeywordSet::Organic).unwrap();
    let query = ListQuery {
        filters: vec![
            Filter {
                field: "volume".to_owned(),
                op: Op::Ge,
                value: json!(100),
            },
            Filter {
                field: "cpc".to_owned(),
                op: Op::Lt,
                value: json!(1.5),
            },
            Filter {
                field: "keyword".to_owned(),
                op: Op::NotContains,
                value: json!(" brand "),
            },
            Filter {
                field: "intent".to_owned(),
                op: Op::Eq,
                value: json!("Commercial"),
            },
            Filter {
                field: "url".to_owned(),
                op: Op::In,
                value: json!(["https://example.com/a", "https://example.com/b"]),
            },
        ],
        order: vec![Order {
            field: "kd".to_owned(),
            direction: Direction::Asc,
        }],
        offset: 0,
    };
    query::apply(&mut task, &query, query::ORGANIC_KEYWORD_FIELDS).unwrap();
    let conditions = task["where"]["and"].as_array().unwrap();
    assert_eq!(conditions.len(), 6);
    assert_eq!(
        conditions[0],
        json!({ "field": "status", "is": ["neq", "right"] })
    );
    assert!(conditions.contains(&json!({ "field": "cpc", "is": ["lt", 150.0] })));
    assert!(conditions.contains(&json!({ "field": "volume", "is": ["gte", 100] })));
    assert!(
        conditions
            .contains(&json!({ "not": { "field": "keyword", "is": ["isubstring", "brand"] } }))
    );
    assert!(conditions.contains(&json!({ "field": "is_commercial", "is": ["eq", true] })));
    assert!(conditions.contains(&json!({ "or": [
        { "field": "best_position_url", "is": ["eq", "https://example.com/a"] },
        { "field": "best_position_url", "is": ["eq", "https://example.com/b"] }
    ] })));
    assert_eq!(task["order_by"], json!("keyword_difficulty:asc"));
    assert_eq!(
        query::columns_of(&query, query::ORGANIC_KEYWORD_FIELDS).len(),
        9
    );

    // The same filters in another order make the same task.
    let mut again =
        site::organic_keywords_task("example.com", &market(), 100, KeywordSet::Organic).unwrap();
    let mut reversed = query.clone();
    reversed.filters.reverse();
    query::apply(&mut again, &reversed, query::ORGANIC_KEYWORD_FIELDS).unwrap();
    assert_eq!(again, task);

    let refused = [
        ListQuery {
            offset: 100,
            ..ListQuery::default()
        },
        ListQuery {
            filters: vec![Filter {
                field: "keyword".to_owned(),
                op: Op::Regex,
                value: json!("^seo"),
            }],
            ..ListQuery::default()
        },
        ListQuery {
            filters: vec![Filter {
                field: "features".to_owned(),
                op: Op::Has,
                value: json!("video"),
            }],
            ..ListQuery::default()
        },
        ListQuery {
            filters: vec![Filter {
                field: "volume".to_owned(),
                op: Op::Ge,
                value: json!("many"),
            }],
            ..ListQuery::default()
        },
        ListQuery {
            order: vec![Order {
                field: "intent".to_owned(),
                direction: Direction::Desc,
            }],
            ..ListQuery::default()
        },
    ];
    for query in refused {
        let mut task = json!({});
        assert!(
            matches!(
                query::apply(&mut task, &query, query::ORGANIC_KEYWORD_FIELDS),
                Err(AhrefsError::Config(_))
            ),
            "{query:?}"
        );
    }
    let mut untouched = json!({ "limit": 10 });
    query::apply(&mut untouched, &ListQuery::default(), query::KEYWORD_FIELDS).unwrap();
    assert_eq!(untouched, json!({ "limit": 10 }));
}

#[test]
fn reads_the_units_left() {
    let own_limit = usage::usage_from_value(&json!({ "limits_and_usage": {
        "subscription": "Lite", "usage_reset_date": "2026-11-01T00:00:00Z",
        "units_limit_workspace": 200_000, "units_usage_workspace": 150_000,
        "units_limit_api_key": 50_000, "units_usage_api_key": 12_000,
        "api_key_expiration_date": "2027-01-01T00:00:00Z"
    }}));
    assert_eq!(own_limit.subscription.as_deref(), Some("Lite"));
    assert_eq!(own_limit.units_left(), Some(38_000));
    assert_eq!(own_limit.resets_on.as_deref(), Some("2026-11-01"));
    assert_eq!(own_limit.key_expires_on.as_deref(), Some("2027-01-01"));

    let workspace = usage::usage_from_value(&json!({ "limits_and_usage": {
        "units_limit_workspace": 200_000, "units_usage_workspace": 150_000,
        "units_limit_api_key": null, "units_usage_api_key": 12_000
    }}));
    assert_eq!(workspace.units_left(), Some(50_000));

    let transport = FakeTransport::new().reply(
        200,
        json!({ "limits_and_usage": { "subscription": "Standard", "units_usage_api_key": 0 } })
            .to_string(),
    );
    let usage = usage::usage(&client(&transport)).unwrap();
    assert_eq!(usage.subscription.as_deref(), Some("Standard"));
    assert_eq!(usage.units_left(), None);
    assert!(
        transport.requests()[0].url.starts_with(
            "https://api.ahrefs.com/v3/subscription-info/limits-and-usage?output=json"
        )
    );
}

#[test]
fn keyword_patterns_become_prefix_suffix_and_substring_conditions() {
    use octopuson_dataforseo::keywords::Pattern;
    let pattern = Pattern::parse("best * dog * shoes").unwrap().unwrap();
    let task = keywords::pattern_task(&pattern, &market(), 200).unwrap();
    assert_eq!(task["keywords"], json!("shoes"));
    assert_eq!(task["match_mode"], json!("phrase"));
    assert_eq!(
        task["where"],
        json!({ "and": [
            { "field": "keyword", "is": ["prefix", "best"] },
            { "field": "keyword", "is": ["substring", "dog"] },
            { "field": "keyword", "is": ["suffix", "shoes"] }
        ] })
    );
    let open = Pattern::parse("* running shoes").unwrap().unwrap();
    let task = keywords::pattern_task(&open, &market(), 100).unwrap();
    assert_eq!(
        task["where"],
        json!({ "field": "keyword", "is": ["suffix", "running shoes"] })
    );
}
