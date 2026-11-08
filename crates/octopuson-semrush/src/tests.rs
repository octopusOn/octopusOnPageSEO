use octopuson_core::http::testing::FakeTransport;
use octopuson_dataforseo::Market;
use octopuson_dataforseo::backlinks::{BacklinkQuery, LinkStatus};
use octopuson_dataforseo::site::{Change, KeywordSet};
use serde_json::{Value, json};

use super::*;

const KEY: &str = "semrush-test-key-0123";

fn market() -> Market {
    Market::new("TR", "tr")
}

type Case = (u16, &'static str, fn(&SemrushError) -> bool);

fn client(transport: &FakeTransport) -> Client<'_> {
    Client::new(transport, KEY).unwrap()
}

fn param(url: &str, name: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| decode(value))
    })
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

/// Lines quoted the way `export_escape=1` writes them.
fn csv(lines: &[&str]) -> String {
    lines
        .iter()
        .map(|line| {
            line.split(';')
                .map(|field| format!("\"{field}\""))
                .collect::<Vec<_>>()
                .join(";")
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}

fn ask(transport: &FakeTransport, task: &Value) -> Vec<Value> {
    client(transport).get(task).unwrap().into_result()
}

#[test]
fn a_key_must_be_given_without_spaces() {
    let transport = FakeTransport::new();
    for invalid in ["", "  ", "a b"] {
        assert!(matches!(
            Client::new(&transport, invalid),
            Err(SemrushError::Config(_))
        ));
    }
}

#[test]
fn asks_with_the_key_in_the_query_always_limits_lines_and_reads_quoted_csv() {
    let transport = FakeTransport::new().reply(
        200,
        csv(&[
            "Keyword;Position;Previous Position;Url;Search Volume;CPC;Competition;Keyword Difficulty Index;Traffic;Keywords SERP Features;Intent",
            "seo;9;10;http://www.seobook.com/;110000;14.82;0.50;88;1930;6, 11, 21, 99;1, 0",
            "seobook;1;0;http://www.seobook.com/;1300;4.54;0.32;40;520;;2",
        ]),
    );
    let task = domain::keywords_task(
        "https://www.SeoBook.com/x",
        &market(),
        50,
        KeywordSet::Organic,
    )
    .unwrap();
    let answer = client(&transport).get(&task).unwrap();

    let url = &transport.requests()[0].url;
    assert!(url.starts_with("https://api.semrush.com/?key="));
    assert_eq!(param(url, "key").as_deref(), Some(KEY));
    assert_eq!(param(url, "type").as_deref(), Some("domain_organic"));
    assert_eq!(param(url, "domain").as_deref(), Some("seobook.com"));
    assert_eq!(param(url, "database").as_deref(), Some("tr"));
    assert_eq!(param(url, "display_limit").as_deref(), Some("50"));
    assert_eq!(param(url, "display_sort").as_deref(), Some("tr_desc"));
    assert_eq!(param(url, "export_escape").as_deref(), Some("1"));
    assert_eq!(
        param(url, "export_columns").unwrap(),
        domain::ORGANIC.export_columns()
    );

    assert_eq!(answer.lines, 2);
    assert_eq!(answer.units(&domain::ORGANIC), 20);
    assert!((units_usd(answer.units(&domain::ORGANIC), 0.05) - 0.001).abs() < 1e-12);
    let ranked = domain::keywords_from_result(&answer.into_result());
    assert_eq!(ranked.total, 2);
    let seo = &ranked.keywords[0];
    assert_eq!(seo.position, Some(9));
    assert_eq!(seo.previous_position, Some(10));
    assert_eq!(seo.change, Change::Up);
    assert_eq!(seo.cpc, Some(14.82));
    assert_eq!(seo.difficulty, Some(88));
    assert!((seo.traffic - 1_930.0).abs() < 1e-9);
    assert!((seo.traffic_value_usd - 1_930.0 * 14.82).abs() < 1e-6);
    assert_eq!(seo.intent.as_deref(), Some("informational"));
    assert_eq!(
        seo.serp_features,
        vec![
            "sitelinks".to_owned(),
            "featured_snippet".to_owned(),
            "people_also_ask".to_owned()
        ]
    );
    assert_eq!(ranked.keywords[1].change, Change::New);
    assert_eq!(ranked.keywords[1].previous_position, None);
    assert_eq!(ranked.keywords[1].intent.as_deref(), Some("navigational"));
}

#[test]
fn a_task_without_a_limit_is_refused_before_anything_is_sent() {
    let transport = FakeTransport::new();
    let mut task =
        domain::keywords_task("example.com", &market(), 10, KeywordSet::Organic).unwrap();
    task["display_limit"] = json!(0);
    assert!(matches!(
        client(&transport).get(&task),
        Err(SemrushError::Config(_))
    ));
    task.as_object_mut().unwrap().remove("display_limit");
    assert!(matches!(
        client(&transport).get(&task),
        Err(SemrushError::Config(_))
    ));
    assert_eq!(transport.requests().len(), 0);
    // One-line reports need none.
    assert!(
        client(&transport)
            .url(&domain::overview_task("example.com", &market()).unwrap())
            .is_ok()
    );
}

#[test]
fn nothing_found_is_an_empty_answer_that_costs_nothing() {
    let transport = FakeTransport::new().reply(200, "ERROR 50 :: NOTHING FOUND\n");
    let task = domain::pages_task("example.com", &market(), 100).unwrap();
    let answer = client(&transport).get(&task).unwrap();
    assert_eq!(answer.lines, 0);
    assert_eq!(answer.units(&domain::PAGES), 0);
    assert_eq!(domain::pages_from_result(&answer.into_result()), Vec::new());
}

#[test]
fn errors_are_told_apart_and_never_show_the_key() {
    let task = domain::overview_task("example.com", &market()).unwrap();
    let cases: Vec<Case> = vec![
        (200, "ERROR 120 :: WRONG KEY - ID PAIR", |error| {
            matches!(error, SemrushError::Auth(_))
        }),
        (200, "ERROR 130 :: API DISABLED", |error| {
            matches!(error, SemrushError::Auth(_))
        }),
        (200, "ERROR 132 :: API UNITS BALANCE IS ZERO", |error| {
            matches!(error, SemrushError::Quota(_))
        }),
        (200, "ERROR 134 :: TOTAL LIMIT EXCEEDED", |error| {
            matches!(error, SemrushError::RateLimited { .. })
        }),
        (200, "ERROR 135 :: API REPORT TYPE DISABLED", |error| {
            matches!(error, SemrushError::Unsupported(_))
        }),
        (
            200,
            "ERROR 10000 :: Wrong parameter 'display_sort'.",
            |error| matches!(error, SemrushError::Rejected(_)),
        ),
        (403, "ERROR 133 :: DB ACCESS DENIED", |error| {
            matches!(error, SemrushError::Auth(_))
        }),
        (429, "", |error| {
            matches!(error, SemrushError::RateLimited { .. })
        }),
        (502, "{\"error\": \"bad gateway\"}", |error| {
            matches!(error, SemrushError::Unavailable(_))
        }),
        (
            402,
            "{\"error\": {\"code\": 402, \"message\": \"no credits\"}}",
            |error| matches!(error, SemrushError::Quota(message) if message.contains("no credits")),
        ),
    ];
    for (status, body, expected) in cases {
        let transport = FakeTransport::new().reply(status, body);
        let error = client(&transport).get(&task).unwrap_err();
        assert!(expected(&error), "{status} {body}: {error:?}");
    }
    let transport = FakeTransport::new().reply(401, format!("invalid key {KEY}"));
    let error = client(&transport).get(&task).unwrap_err();
    assert!(
        matches!(&error, SemrushError::Auth(message) if !message.contains(KEY)),
        "{error:?}"
    );
}

#[test]
fn columns_left_out_are_read_by_their_titles() {
    // Semrush's own example asks six columns and sends five.
    let transport = FakeTransport::new().reply(
        200,
        "Keyword;Search Volume;CPC;Competition;Number of Results\nebay;45500000;0.54;0.01;1880000000\nseo;110000;14.82;0.5;678000000\n",
    );
    let mut task = keywords::overview_task(
        &["eBay".to_owned(), "seo".to_owned(), "seo".to_owned()],
        &market(),
    )
    .unwrap();
    assert_eq!(task["phrase"], json!("ebay;seo"));
    task["export_columns"] = json!("Ph,Nq,Cp,Co,Nr,Td");
    let list = keywords::keyword_list_from_result(&ask(&transport, &task));
    assert_eq!(list.total, 2);
    assert_eq!(list.keywords[0].volume, Some(45_500_000));
    assert_eq!(list.keywords[1].cpc, Some(14.82));
    assert_eq!(list.keywords[1].results, Some(678_000_000));

    let unknown = FakeTransport::new().reply(200, "Keyword;Mystery\nseo;1\n");
    assert!(matches!(
        client(&unknown).get(&task),
        Err(SemrushError::Invalid(_))
    ));
}

#[test]
fn quoted_fields_keep_their_semicolons_and_quotes() {
    let transport = FakeTransport::new().reply(
        200,
        "\"page_ascore\";\"source_url\";\"source_title\";\"target_url\";\"anchor\";\"nofollow\";\"image\";\"external_num\";\"first_seen\";\"last_seen\";\"newlink\";\"lostlink\"\n\
         \"80\";\"https://www.journaldunet.com/a\";\"JDN; \"\"news\"\"\";\"https://example.com/x\";\"read\";\"false\";\"true\";\"137\";\"1578929242\";\"1578990011\";\"true\";\"false\"\n",
    );
    let task = backlinks::backlinks_task("example.com", BacklinkQuery::default(), 100).unwrap();
    let links = backlinks::backlinks_from_result(&ask(&transport, &task));
    assert_eq!(links.len(), 1);
    let link = &links[0];
    assert_eq!(link.title.as_deref(), Some("JDN; \"news\""));
    assert_eq!(link.domain_from.as_deref(), Some("www.journaldunet.com"));
    assert_eq!(link.tld.as_deref(), Some("com"));
    assert!(link.dofollow);
    assert_eq!(link.kind.as_deref(), Some("image"));
    assert_eq!(link.page_rank, Some(80));
    assert_eq!(link.first_seen.as_deref(), Some("2020-01-13"));
    assert!(link.is_new && !link.is_lost);
    assert_eq!(link.page_external_links, Some(137));
    let url = &transport.requests()[0].url;
    assert!(url.starts_with("https://api.semrush.com/analytics/v1/?key="));
    assert_eq!(param(url, "target_type").as_deref(), Some("root_domain"));
}

#[test]
fn backlink_lists_are_asked_by_status() {
    let lost = backlinks::backlinks_task(
        "https://example.com/page",
        BacklinkQuery {
            status: LinkStatus::Lost,
            dofollow_only: true,
            one_per_domain: false,
        },
        20_000,
    )
    .unwrap();
    assert_eq!(lost["target_type"], json!("url"));
    assert_eq!(
        lost["display_filter"],
        json!("+|type||lostlink|+|type||follow")
    );
    assert_eq!(lost["display_limit"], json!(MAX_LINES));
    let sub = backlinks::summary_task("blog.example.com").unwrap();
    assert_eq!(sub["target_type"], json!("domain"));
    for query in [
        BacklinkQuery {
            status: LinkStatus::Broken,
            ..BacklinkQuery::default()
        },
        BacklinkQuery {
            one_per_domain: true,
            ..BacklinkQuery::default()
        },
    ] {
        assert!(matches!(
            backlinks::backlinks_task("example.com", query, 10),
            Err(SemrushError::Unsupported(_))
        ));
    }
}

#[test]
fn reads_link_profiles_domains_anchors_and_history() {
    let summary = backlinks::summary_from_result(
        "example.com",
        &[json!({ "type": "backlinks_overview", "lines": [{
            "ascore": "74", "total": "22063983", "domains_num": "49145", "urls_num": "13059030",
            "ips_num": "47793", "ipclassc_num": "22956", "follows_num": "20457307",
            "nofollows_num": "1606307", "sponsored_num": "258", "ugc_num": "1475",
            "texts_num": "21784602", "images_num": "278624", "forms_num": "437", "frames_num": "0"
        }]})],
    );
    assert_eq!(summary.rank, Some(74));
    assert_eq!(summary.referring_domains, 49_145);
    assert_eq!(summary.referring_subnets, 22_956);
    assert_eq!(summary.attributes[0].name, "nofollow");
    assert_eq!(summary.link_types.len(), 3);
    assert_eq!(backlinks::OVERVIEW.units_for(1), 40);
    assert_eq!(backlinks::OVERVIEW.units_for(0), 40);

    let domains = backlinks::referring_domains_from_result(&[json!({ "lines": [
        { "domain_ascore": "86", "domain": "libsyn.com", "backlinks_num": "1850868", "first_seen": "1495338484" }
    ]})]);
    assert_eq!(domains[0].rank, Some(86));
    assert_eq!(domains[0].first_seen.as_deref(), Some("2017-05-21"));

    let anchors = backlinks::anchors_from_result(&[json!({ "lines": [
        { "anchor": "more", "domains_num": "57", "backlinks_num": "153884" }
    ]})]);
    assert_eq!(anchors[0].referring_domains, 57);

    let history = backlinks::history_from_result(&[json!({ "lines": [
        { "date": "1618185600", "backlinks_num": "18768868", "domains_num": "266988", "score": "71" },
        { "date": "1617580800", "backlinks_num": "19005841", "domains_num": "270238", "score": "70" },
        { "date": "1616976000", "backlinks_num": "19145818", "domains_num": "270371", "score": "70" }
    ]})]);
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].month, "2021-03");
    assert_eq!(history[1].month, "2021-04");
    assert_eq!(history[1].referring_domains, 266_988);
    assert_eq!(history[1].rank, Some(71));
    let task = backlinks::history_task("https://www.example.com/x", 24).unwrap();
    assert_eq!(task["target"], json!("example.com"));
    assert_eq!(task["display_limit"], json!(120));
}

#[test]
fn reads_a_domain_overview_history_pages_and_competitors() {
    let overview = domain::overview_from_result(
        "seobook.com",
        &[
            json!({ "lines": [{ "Dn": "seobook.com", "Rk": "24041", "Or": "5249", "Ot": "37332",
            "Oc": "143496", "Ad": "0", "At": "0", "Ac": "0" }] }),
        ],
    );
    assert_eq!(overview.organic.keywords, 5_249);
    assert!((overview.organic.traffic_value_usd - 143_496.0).abs() < 1e-9);
    assert_eq!(overview.organic.pos_4_10, 0);
    assert_eq!(
        domain::overview_from_result("x.com", &[]).organic.keywords,
        0
    );

    let history = domain::history_from_result(&[json!({ "lines": [
        { "Rk": "19", "Or": "31504470", "Ot": "130638193", "Oc": "86905921", "Ad": "855962", "At": "25237906", "Ac": "18531300", "Dt": "20181215" },
        { "Rk": "19", "Or": "31428334", "Ot": "130546351", "Oc": "87216370", "Ad": "781997", "At": "24688558", "Ac": "18258152", "Dt": "20181115" }
    ]})]);
    assert_eq!((history[0].year, history[0].month), (2018, 11));
    assert_eq!(history[1].organic.keywords, 31_504_470);
    assert_eq!(history[1].paid.keywords, 855_962);

    let pages = domain::pages_from_result(&[
        json!({ "lines": [{ "Ur": "https://example.com/", "Pc": "40", "Tg": "900" }] }),
    ]);
    assert_eq!(pages[0].organic.keywords, 40);

    let competitors = domain::competitors_from_result(
        "seobook.com",
        &[json!({ "lines": [
            { "Dn": "seobook.com", "Np": "999" },
            { "Dn": "seochat.com", "Np": "338", "Or": "11021", "Ot": "5640", "Oc": "9690" }
        ]})],
    );
    assert_eq!(competitors.len(), 1);
    assert_eq!(competitors[0].shared_keywords, 338);
    assert_eq!(competitors[0].keywords, 11_021);

    let lost = domain::keywords_task("example.com", &market(), 100, KeywordSet::Lost).unwrap();
    assert_eq!(lost["display_positions"], json!("lost"));
    let paid = domain::keywords_task("example.com", &market(), 100, KeywordSet::Paid).unwrap();
    assert_eq!(paid["type"], json!("domain_adwords"));
    assert_eq!(domain::keywords_report(KeywordSet::Paid).units, 20);
}

#[test]
fn markets_need_a_semrush_database() {
    assert_eq!(database_of("GB").unwrap(), "uk");
    assert_eq!(database_of("tr").unwrap(), "tr");
    assert!(matches!(database_of("xx"), Err(SemrushError::Config(_))));
    assert!(domain::overview_task("example.com", &Market::new("aq", "en")).is_err());
}

#[test]
fn reads_keyword_ideas_questions_and_result_pages() {
    let phrase =
        keywords::matching_task("SEO tools", &market(), keywords::Matching::Phrase, 200).unwrap();
    assert_eq!(phrase["type"], json!("phrase_fullsearch"));
    assert_eq!(phrase["display_filter"], json!("+|Ph|Co|seo tools"));
    let questions =
        keywords::matching_task("seo", &market(), keywords::Matching::Questions, 200).unwrap();
    assert_eq!(questions["type"], json!("phrase_questions"));
    assert!(keywords::related_task("a|b", &market(), 10).is_err());

    let list = keywords::keyword_list_from_result(&[json!({ "lines": [
        { "Ph": "best seo", "Nq": "880", "Cp": "6.55", "Co": "0.33", "Nr": "631000000", "Kd": "55", "In": "0, 1", "Fk": "4, 6, 11, 22" }
    ]})]);
    let best = &list.keywords[0];
    assert_eq!(best.intent.as_deref(), Some("commercial"));
    assert_eq!(best.other_intents, vec!["informational".to_owned()]);
    assert_eq!(best.competition, Some(0.33));
    assert_eq!(
        best.serp_features,
        vec![
            "top_stories".to_owned(),
            "sitelinks".to_owned(),
            "featured_snippet".to_owned(),
            "faq".to_owned()
        ]
    );

    let task = keywords::serp_task("seo", &market(), 5).unwrap();
    assert_eq!(task["display_limit"], json!(10));
    assert!(task.get("display_sort").is_none());
    let page = keywords::serp_from_result(
        "seo",
        &[json!({ "lines": [
            { "Po": "1", "Dn": "moz.com", "Ur": "https://moz.com/beginners-guide-to-seo", "Fk": "6, 21" },
            { "Po": "2", "Dn": "", "Ur": "https://Developers.Google.com/search", "Fk": "21" }
        ]})],
    );
    assert_eq!(page.organic.len(), 2);
    assert_eq!(
        page.organic[1].domain.as_deref(),
        Some("developers.google.com")
    );
    assert_eq!(page.organic[1].rank, Some(2));
    assert_eq!(
        page.features,
        vec!["sitelinks".to_owned(), "people_also_ask".to_owned()]
    );
}

#[test]
fn reads_the_keyword_gap_of_up_to_five_domains() {
    let task = gap::matrix_task(
        "nike.com",
        &[
            "www.adidas.com".to_owned(),
            "nike.com".to_owned(),
            "reebok.com".to_owned(),
        ],
        &market(),
        500,
    )
    .unwrap();
    assert_eq!(
        task["domains"],
        json!("*|or|nike.com|+|or|adidas.com|+|or|reebok.com")
    );
    assert_eq!(task["export_columns"], json!("Ph,P0,P1,P2,Nq,Cp,Kd"));
    assert!(gap::matrix_task("nike.com", &[], &market(), 10).is_err());
    let many: Vec<String> = (0..5).map(|index| format!("rival{index}.com")).collect();
    assert!(gap::matrix_task("nike.com", &many, &market(), 10).is_err());

    let competitors = vec!["adidas.com".to_owned(), "reebok.com".to_owned()];
    let matrix = gap::matrix_from_result(
        "nike.com",
        &competitors,
        &[json!({ "lines": [
            { "Ph": "shoes", "P0": "69", "P1": "33", "P2": "81", "Nq": "1500000", "Cp": "0.91", "Kd": "90" },
            { "Ph": "running shoes", "P0": "0", "P1": "21", "P2": "22", "Nq": "201000", "Cp": "0.88" },
            { "Ph": "air max", "P0": "1", "P1": "0", "P2": "0", "Nq": "90000" }
        ]})],
        500,
    );
    assert_eq!(matrix.own, "nike.com");
    assert_eq!(matrix.competitors, competitors);
    assert_eq!(matrix.keywords_per_domain, vec![2, 2, 2]);
    assert_eq!(matrix.keywords.len(), 3);
    let missing = &matrix.keywords[1];
    assert!(missing.rankings[0].is_none());
    assert_eq!(missing.rankings[1].as_ref().unwrap().position, Some(21));
    assert!(missing.groups.contains(&"missing".to_owned()));
    assert!(matrix.keywords[2].groups.contains(&"unique".to_owned()));
    assert!(matrix.counts["missing"] >= 1);
    assert_eq!(gap::DOMAINS.units_for(500), 40_000);
}

#[test]
fn reads_the_units_left() {
    assert_eq!(usage::units_from_text("1, 000\n"), Some(1_000));
    assert_eq!(usage::units_from_text("2500000"), Some(2_500_000));
    assert_eq!(usage::units_from_text("ERROR 120"), None);
    let transport = FakeTransport::new().reply(200, "48,250");
    assert_eq!(client(&transport).units_left().unwrap(), 48_250);
    let url = &transport.requests()[0].url;
    assert!(url.starts_with("https://www.semrush.com/users/countapiunits.html?key="));
    let refused = FakeTransport::new().reply(200, "ERROR 120 :: WRONG KEY - ID PAIR");
    assert!(matches!(
        client(&refused).units_left(),
        Err(SemrushError::Auth(_))
    ));
}

#[test]
#[allow(clippy::too_many_lines)] // one query through every kind of field
fn list_queries_become_display_filters_sorts_and_offsets() {
    use octopuson_dataforseo::query::{Direction, Filter, ListQuery, Op, Order};
    let mut task =
        domain::keywords_task("example.com", &market(), 100, KeywordSet::Organic).unwrap();
    let filter = |field: &str, op: Op, value: Value| Filter {
        field: field.to_owned(),
        op,
        value,
    };
    let query = ListQuery {
        filters: vec![
            filter("volume", Op::Ge, json!(100)),
            filter("cpc", Op::Lt, json!(1.5)),
            filter("keyword", Op::NotContains, json!(" brand ")),
            filter("intent", Op::Eq, json!("Transactional")),
            filter("position", Op::Le, json!(10)),
        ],
        order: vec![Order {
            field: "kd".to_owned(),
            direction: Direction::Asc,
        }],
        offset: 200,
    };
    query::apply(&mut task, &query, query::DOMAIN_KEYWORD_FIELDS).unwrap();
    assert_eq!(
        task["display_filter"],
        json!("+|Cp|Lt|1.5|+|In|Eq|3|-|Nq|Lt|100|-|Ph|Co|brand|-|Po|Gt|10")
    );
    assert_eq!(task["display_sort"], json!("kd_asc"));
    assert_eq!(task["display_offset"], json!(200));
    assert_eq!(task["display_limit"], json!(300));
    assert_eq!(query::lines_asked(&task), 100);

    let mut again =
        domain::keywords_task("example.com", &market(), 100, KeywordSet::Organic).unwrap();
    let mut reversed = query.clone();
    reversed.filters.reverse();
    query::apply(&mut again, &reversed, query::DOMAIN_KEYWORD_FIELDS).unwrap();
    assert_eq!(again, task);

    let mut phrase =
        keywords::matching_task("seo", &market(), keywords::Matching::Phrase, 10).unwrap();
    query::apply(
        &mut phrase,
        &ListQuery {
            filters: vec![filter("volume", Op::Gt, json!(1000))],
            ..ListQuery::default()
        },
        query::KEYWORD_FIELDS,
    )
    .unwrap();
    assert_eq!(phrase["display_filter"], json!("+|Ph|Co|seo|+|Nq|Gt|1000"));

    let mut links = backlinks::backlinks_task("example.com", BacklinkQuery::default(), 10).unwrap();
    query::apply(
        &mut links,
        &ListQuery {
            filters: vec![
                filter("dofollow", Op::Eq, json!(true)),
                filter("anchor", Op::Contains, json!("shoes")),
            ],
            ..ListQuery::default()
        },
        query::BACKLINK_FIELDS,
    )
    .unwrap();
    assert_eq!(
        links["display_filter"],
        json!("+|anchor||shoes|+|type||follow")
    );

    let refused = [
        ListQuery {
            filters: vec![filter("keyword", Op::Regex, json!("^a"))],
            ..ListQuery::default()
        },
        ListQuery {
            filters: vec![filter("keyword", Op::Contains, json!("a|b"))],
            ..ListQuery::default()
        },
        ListQuery {
            filters: vec![filter("features", Op::Has, json!("video"))],
            ..ListQuery::default()
        },
        ListQuery {
            order: vec![
                Order {
                    field: "volume".to_owned(),
                    direction: Direction::Desc,
                },
                Order {
                    field: "kd".to_owned(),
                    direction: Direction::Asc,
                },
            ],
            ..ListQuery::default()
        },
        ListQuery {
            order: vec![Order {
                field: "keyword".to_owned(),
                direction: Direction::Asc,
            }],
            ..ListQuery::default()
        },
        ListQuery {
            offset: 200_000,
            ..ListQuery::default()
        },
    ];
    for query in refused {
        let mut task = json!({ "display_limit": 10 });
        assert!(
            matches!(
                query::apply(&mut task, &query, query::DOMAIN_KEYWORD_FIELDS),
                Err(SemrushError::Config(_))
            ),
            "{query:?}"
        );
    }
    let mut ranked = json!({ "display_limit": 10 });
    assert!(
        query::apply(
            &mut ranked,
            &ListQuery {
                filters: vec![filter("rank", Op::Gt, json!(10))],
                ..ListQuery::default()
            },
            query::REFERRING_DOMAIN_FIELDS,
        )
        .is_err()
    );
}

#[test]
fn keyword_patterns_become_begins_ends_and_contains_filters() {
    use octopuson_dataforseo::keywords::Pattern;
    let pattern = Pattern::parse("best * for dogs").unwrap().unwrap();
    let task = keywords::pattern_task(&pattern, &market(), 100).unwrap();
    assert_eq!(task["type"], json!("phrase_fullsearch"));
    assert_eq!(task["phrase"], json!("for dogs"));
    assert_eq!(
        task["display_filter"],
        json!("+|Ph|Bw|best|+|Ph|Ew|for dogs")
    );
    let open = Pattern::parse("seo * *").unwrap().unwrap();
    let task = keywords::pattern_task(&open, &market(), 100).unwrap();
    assert_eq!(task["display_filter"], json!("+|Ph|Bw|seo"));
    let barred = Pattern::parse("a|b *").unwrap().unwrap();
    assert!(keywords::pattern_task(&barred, &market(), 10).is_err());
}
