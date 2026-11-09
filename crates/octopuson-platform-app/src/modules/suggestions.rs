//! Suggested searches for Keyword Research, free from what the project already holds: queries
//! the site ranks for just below the top three or on page two in Search Console, the topics many
//! of its searches share, and the topics of its main pages in the latest site audit.
//!
//! Only short searches are suggested (three words at most): a longer search finds ideas that
//! drift off its topic, and the long tail is among a short search's ideas. Searches naming the
//! brand or a competitor are left out: they are no topic to research.

use std::collections::{HashMap, HashSet};

use octopuson_platform::{Period, ProjectRow, SearchKind, SearchRow};
use octopuson_text::{Language, is_stopword, lower, tokens};
use serde::{Deserialize, Serialize};

use super::crawl_views::{self, PageHeading};
use super::gsc::{brand_terms, compact, is_brand};
use crate::AppError;
use crate::router::{Context, Router};

/// Searches suggested at most.
const MAX_SUGGESTIONS: usize = 10;

/// Words of a suggested search at most.
const MAX_WORDS: usize = 3;

/// Searches of each Search Console band at most: the higher band has far more impressions and
/// would crowd out page two.
const PER_BAND: usize = 3;

/// Topics of the site's searches at most.
const SEARCH_TOPICS: usize = 2;

/// Searches a topic is shared by at least.
const TOPIC_SEARCHES: u32 = 3;

/// Search Console queries read.
const QUERY_ROWS: u32 = 5_000;

/// Why a search is suggested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Reason {
    /// Search Console: the site ranks 4–6.
    CloseToTopThree,
    /// Search Console: the site ranks on page two.
    CloseToPageOne,
    /// Two words many of the site's searches share in Search Console.
    SearchTopic,
    /// The heading of one of the site's main pages in the latest audit.
    SitePage,
}

/// Where the site ranks, rounded: just below the top three, then page two. Lower on page one is
/// too far from the top three to call close.
const BANDS: [(Reason, f64, f64); 2] = [
    (Reason::CloseToTopThree, 4.0, 6.0),
    (Reason::CloseToPageOne, 11.0, 20.0),
];

/// A search worth researching.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Suggestion {
    keyword: String,
    reason: Reason,
    /// Average position in Search Console.
    #[serde(skip_serializing_if = "Option::is_none")]
    position: Option<f64>,
    /// Impressions in Search Console's period.
    #[serde(skip_serializing_if = "Option::is_none")]
    impressions: Option<f64>,
    /// Searches sharing the topic.
    #[serde(skip_serializing_if = "Option::is_none")]
    searches: Option<u32>,
    /// The page whose heading it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

impl Suggestion {
    const fn new(keyword: String, reason: Reason) -> Self {
        Self {
            keyword,
            reason,
            position: None,
            impressions: None,
            searches: None,
            url: None,
        }
    }
}

#[derive(Debug, Serialize)]
struct Suggested {
    suggestions: Vec<Suggestion>,
    /// Search Console's queries are synced.
    search_console: bool,
    /// A finished site audit's pages are read.
    audit: bool,
}

/// Pages every site has, not topics.
#[rustfmt::skip]
const GENERIC_PAGES: &[&str] = &[
    // English
    "home", "homepage", "home page", "welcome", "contact", "contact us", "about", "about us",
    "blog", "news", "faq", "faqs", "help", "support", "privacy", "privacy policy",
    "cookie policy", "cookies", "terms", "terms and conditions", "terms of service", "imprint",
    "legal", "cart", "basket", "checkout", "login", "log in", "sign in", "sign up", "register",
    "my account", "account", "search", "search results", "sitemap", "page not found",
    "not found", "shop", "store", "products", "all products", "services", "our services",
    "careers", "jobs", "team", "our team", "gallery", "portfolio", "testimonials", "reviews",
    "wishlist", "thank you", "returns", "shipping", "categories", "tags", "archive",
    "archives", "sale", "offers",
    // Turkish
    "anasayfa", "ana sayfa", "hoş geldiniz", "iletişim", "bize ulaşın", "hakkımızda",
    "biz kimiz", "haberler", "duyurular", "sss", "sıkça sorulan sorular", "yardım", "destek",
    "gizlilik", "gizlilik politikası", "çerez politikası", "kvkk", "aydınlatma metni",
    "kvkk aydınlatma metni", "kullanım koşulları", "mesafeli satış sözleşmesi",
    "satış sözleşmesi", "iade ve değişim", "iade koşulları", "teslimat", "kargo", "sepet",
    "sepetim", "ödeme", "giriş", "giriş yap", "üye ol", "kayıt ol", "hesabım", "üyelik",
    "arama", "arama sonuçları", "site haritası", "sayfa bulunamadı", "mağaza", "ürünler",
    "tüm ürünler", "hizmetler", "hizmetlerimiz", "kariyer", "ekibimiz", "galeri",
    "referanslar", "yorumlar", "favorilerim", "teşekkürler", "kategoriler", "etiketler",
    "arşiv", "kampanyalar", "indirimler", "yeni ürünler",
    // German
    "startseite", "willkommen", "kontakt", "über uns", "aktuelles", "hilfe", "datenschutz",
    "datenschutzerklärung", "impressum", "agb", "warenkorb", "kasse", "anmelden",
    "registrieren", "mein konto", "suche", "seite nicht gefunden", "produkte", "leistungen",
    "unsere leistungen", "karriere", "galerie", "referenzen", "versand", "rückgabe",
    "kategorien", "angebote",
    // Spanish
    "inicio", "bienvenido", "contacto", "contáctanos", "sobre nosotros", "quiénes somos",
    "noticias", "preguntas frecuentes", "ayuda", "privacidad", "política de privacidad",
    "política de cookies", "aviso legal", "términos y condiciones", "carrito", "pagar",
    "iniciar sesión", "registrarse", "mi cuenta", "buscar", "mapa del sitio",
    "página no encontrada", "tienda", "productos", "servicios", "nuestros servicios", "empleo",
    "equipo", "galería", "envíos", "devoluciones", "categorías", "ofertas",
];

/// Words that shape a search rather than name its topic (price, audience, intent), and
/// Spanish stop words, which the text analyzer does not know.
#[rustfmt::skip]
const MODIFIERS: &[&str] = &[
    // English
    "price", "prices", "pricing", "cost", "costs", "cheap", "best", "top", "near", "online",
    "buy", "review", "reviews", "vs", "free", "sale", "discount", "men", "mens", "women",
    "womens", "kids",
    // Turkish
    "fiyat", "fiyatı", "fiyatları", "ucuz", "iyi", "indirim", "indirimli", "modelleri",
    "modeli", "nedir", "nasıl", "nerede", "satın", "al", "yakın", "yakınımda",
    "kampanya", "kadın", "erkek", "çocuk",
    // German
    "preis", "preise", "kosten", "günstig", "beste", "kaufen", "test", "angebot", "herren",
    "damen", "kinder",
    // Spanish
    "precio", "precios", "barato", "baratos", "mejor", "mejores", "comprar", "oferta",
    "hombre", "mujer", "niños", "de", "la", "el", "en", "y", "para", "con", "por", "los",
    "las", "del", "un", "una", "que", "como",
];

/// A query as research writes it: lowercase with the language's rules, single spaces.
fn query_text(query: &str, language: Language) -> String {
    lower(query, language)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn round(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Short searches the site ranks for just below the top three or on page two, the most seen
/// first in each band.
fn bands(rows: &[SearchRow], terms: &[String], language: Language) -> Vec<Suggestion> {
    let mut rows: Vec<&SearchRow> = rows
        .iter()
        .filter(|row| {
            let words = row.key.split_whitespace().count();
            (1..=MAX_WORDS).contains(&words) && !is_brand(&row.key, terms)
        })
        .collect();
    rows.sort_by(|a, b| {
        b.impressions
            .total_cmp(&a.impressions)
            .then_with(|| a.key.cmp(&b.key))
    });
    BANDS
        .iter()
        .flat_map(|&(reason, first, last)| {
            rows.iter()
                .filter(move |row| {
                    let rank = row.position.round();
                    rank >= first && rank <= last
                })
                .take(PER_BAND)
                .map(move |row| Suggestion {
                    position: Some(round(row.position)),
                    impressions: Some(row.impressions.round()),
                    ..Suggestion::new(query_text(&row.key, language), reason)
                })
        })
        .collect()
}

/// A word that can begin or end a topic: not a stop word or a modifier, not a number.
fn topic_word(word: &str, language: Language) -> bool {
    word.chars().count() >= 2
        && !word.chars().all(|ch| ch.is_ascii_digit())
        && !is_stopword(word, language)
        && !MODIFIERS.contains(&word)
}

/// Two words many of the site's searches share (`kitchen remodeling` in `kitchen remodeling
/// cost` and `kitchen remodeling ideas`), the most seen first.
fn search_topics(rows: &[SearchRow], terms: &[String], language: Language) -> Vec<Suggestion> {
    let mut topics: HashMap<String, (f64, u32)> = HashMap::new();
    for row in rows.iter().filter(|row| !is_brand(&row.key, terms)) {
        let words: Vec<String> = tokens(&row.key, language);
        let mut seen = HashSet::new();
        for pair in words.windows(2) {
            if !pair.iter().all(|word| topic_word(word, language)) {
                continue;
            }
            let topic = pair.join(" ");
            if seen.insert(topic.clone()) {
                let entry = topics.entry(topic).or_default();
                entry.0 += row.impressions;
                entry.1 += 1;
            }
        }
    }
    let mut shared: Vec<(String, f64, u32)> = topics
        .into_iter()
        .filter(|(_, (_, searches))| *searches >= TOPIC_SEARCHES)
        .map(|(topic, (impressions, searches))| (topic, impressions, searches))
        .collect();
    shared.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    shared
        .into_iter()
        .take(SEARCH_TOPICS)
        .map(|(topic, impressions, searches)| Suggestion {
            impressions: Some(impressions.round()),
            searches: Some(searches),
            ..Suggestion::new(topic, Reason::SearchTopic)
        })
        .collect()
}

/// The topic a heading or title names: its first part that is not the brand (`Kitchen
/// Remodeling | Example` → `kitchen remodeling`), when it is short and not a page every site has.
fn heading_topic(text: &str, terms: &[String], language: Language) -> Option<String> {
    let part = text
        .split(['|', '–', '—', '·', ':'])
        .flat_map(|part| part.split(" - "))
        .map(str::trim)
        .find(|part| !part.is_empty() && !is_brand(part, terms))?;
    let words = tokens(part, language);
    let topic = words.join(" ");
    let fits = (1..=MAX_WORDS).contains(&words.len())
        && topic.chars().count() >= 3
        && words.iter().any(|word| topic_word(word, language))
        && !GENERIC_PAGES.contains(&topic.as_str());
    fits.then_some(topic)
}

/// Topics of the site's main pages: their short headings, or their titles' first part, the
/// most linked pages first.
fn site_topics(pages: &[PageHeading], terms: &[String], language: Language) -> Vec<Suggestion> {
    let mut pages: Vec<&PageHeading> = pages.iter().collect();
    pages.sort_by(|a, b| b.inlinks.cmp(&a.inlinks).then_with(|| a.url.cmp(&b.url)));
    pages
        .into_iter()
        .filter_map(|page| {
            let topic = heading_topic(&page.h1, terms, language)
                .or_else(|| heading_topic(&page.title, terms, language))?;
            Some(Suggestion {
                url: Some(page.url.clone()),
                ..Suggestion::new(topic, Reason::SitePage)
            })
        })
        .collect()
}

/// Each search once, in the order found, at most [`MAX_SUGGESTIONS`].
fn merged(suggestions: Vec<Suggestion>) -> Vec<Suggestion> {
    let mut seen = HashSet::new();
    suggestions
        .into_iter()
        .filter(|suggestion| {
            !suggestion.keyword.is_empty() && seen.insert(suggestion.keyword.clone())
        })
        .take(MAX_SUGGESTIONS)
        .collect()
}

/// What names the brand or a competitor: the brand's terms and the name of each competitor's
/// domain (`rival` of `rival.com.tr`).
fn named_terms(project: &ProjectRow) -> Vec<String> {
    let mut terms = brand_terms(project);
    terms.extend(
        project
            .competitors
            .iter()
            .filter_map(|domain| domain.trim_start_matches("www.").split('.').next())
            .map(compact)
            .filter(|name| name.chars().count() >= 3),
    );
    terms.sort();
    terms.dedup();
    terms
}

#[derive(Debug, Deserialize)]
struct ProjectAsk {
    project_id: i64,
}

/// Searches to research next, free from Search Console and the latest site audit.
fn suggested_searches(context: &Context<'_>, ask: ProjectAsk) -> Result<Suggested, AppError> {
    let workspace = context.workspace;
    let (project, queries) = {
        let store = workspace.store()?;
        let project = store.project(ask.project_id)?;
        let queries = store.gsc_rows(project.id, SearchKind::Query, Period::Now, QUERY_ROWS)?;
        (project, queries)
    };
    let language = Language::from_code(&project.language);
    let terms = named_terms(&project);
    // An unreadable crawl only leaves its topics out.
    let pages = crawl_views::page_headings(workspace, project.id)
        .ok()
        .flatten();
    let mut found = bands(&queries, &terms, language);
    found.extend(search_topics(&queries, &terms, language));
    if let Some(pages) = &pages {
        found.extend(site_topics(pages, &terms, language));
    }
    Ok(Suggested {
        suggestions: merged(found),
        search_console: !queries.is_empty(),
        audit: pages.is_some(),
    })
}

/// Adds the module's commands.
pub fn register(router: &mut Router) {
    router.add("suggested_searches", suggested_searches);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &str, impressions: f64, position: f64) -> SearchRow {
        SearchRow {
            key: key.to_owned(),
            clicks: impressions / 50.0,
            impressions,
            position,
        }
    }

    fn page(url: &str, h1: &str, title: &str, inlinks: i64) -> PageHeading {
        PageHeading {
            url: url.to_owned(),
            h1: h1.to_owned(),
            title: title.to_owned(),
            inlinks,
        }
    }

    fn keywords(suggestions: &[Suggestion]) -> Vec<&str> {
        suggestions
            .iter()
            .map(|suggestion| suggestion.keyword.as_str())
            .collect()
    }

    #[test]
    fn search_console_suggests_short_searches_just_below_the_top() {
        let terms = vec!["ornekmagaza".to_owned()];
        let rows = [
            row("Beyaz  Sneaker", 9_000.0, 4.4),
            row("koşu ayakkabısı", 20_000.0, 5.6),
            row("spor ayakkabı", 30_000.0, 7.0),
            row("örnek mağaza iade", 5_000.0, 5.0),
            row("ayakkabı numarası nasıl seçilir", 8_000.0, 5.0),
            row("kışlık bot", 4_000.0, 6.4),
            row("çizme", 100.0, 5.0),
            row("deri bot erkek", 7_000.0, 12.8),
            row("trail koşu ayakkabısı", 6_000.0, 20.4),
            row("rakip", 9_000.0, 21.0),
        ];
        let found = bands(&rows, &terms, Language::Turkish);
        assert_eq!(
            keywords(&found),
            [
                "koşu ayakkabısı",
                "beyaz sneaker",
                "kışlık bot",
                "deri bot erkek",
                "trail koşu ayakkabısı"
            ]
        );
        assert_eq!(found[0].reason, Reason::CloseToTopThree);
        assert_eq!(found[0].position, Some(5.6));
        assert_eq!(found[3].reason, Reason::CloseToPageOne);
        // `çizme` ranks 5 but is seen least; the band already has its three.
        assert!(!keywords(&found).contains(&"çizme"));
    }

    #[test]
    fn a_topic_is_two_words_many_searches_share() {
        let rows = [
            row("kitchen remodeling cost", 900.0, 14.0),
            row("kitchen remodeling ideas", 700.0, 9.0),
            row("small kitchen remodeling", 500.0, 22.0),
            row("bathroom remodeling cost", 400.0, 30.0),
            row("remodeling cost calculator", 300.0, 30.0),
            row("cost of remodeling", 200.0, 30.0),
            row("example kitchen remodeling", 9_000.0, 1.0),
        ];
        let terms = vec!["example".to_owned()];
        let found = search_topics(&rows, &terms, Language::English);
        assert_eq!(keywords(&found), ["kitchen remodeling"]);
        assert_eq!(found[0].searches, Some(3));
        assert_eq!(found[0].impressions, Some(2_100.0));
    }

    #[test]
    fn the_sites_main_pages_name_its_topics() {
        let terms = vec!["ornekmagaza".to_owned()];
        let pages = [
            page(
                "https://example.com/",
                "Her adımda konfor ve stil sizinle",
                "Örnek Mağaza",
                90,
            ),
            page(
                "https://example.com/iletisim",
                "İletişim",
                "İletişim | Örnek Mağaza",
                90,
            ),
            page(
                "https://example.com/kosu",
                "Koşu Ayakkabıları",
                "Koşu Ayakkabıları | Örnek Mağaza",
                80,
            ),
            page(
                "https://example.com/bot",
                "",
                "Örnek Mağaza – Kışlık Botlar",
                60,
            ),
            page(
                "https://example.com/blog/x",
                "2025'in en iyi koşu ayakkabıları ve seçme rehberi",
                "Blog",
                2,
            ),
            page(
                "https://example.com/sneaker",
                "Sneaker",
                "Sneaker modelleri",
                70,
            ),
        ];
        let found = site_topics(&pages, &terms, Language::Turkish);
        assert_eq!(
            keywords(&found),
            ["koşu ayakkabıları", "sneaker", "kışlık botlar"]
        );
        assert_eq!(found[0].url.as_deref(), Some("https://example.com/kosu"));
        assert_eq!(found[0].reason, Reason::SitePage);
    }

    #[test]
    fn each_search_is_suggested_once_and_ten_at_most() {
        let many: Vec<Suggestion> = (0..15)
            .map(|n| Suggestion::new(format!("search {}", n % 12), Reason::SitePage))
            .collect();
        let found = merged(many);
        assert_eq!(found.len(), MAX_SUGGESTIONS);
        assert_eq!(found[0].keyword, "search 0");
        assert_eq!(found[9].keyword, "search 9");
    }
}
