//! Telling search engines that a scan's dead pages are gone, through IndexNow: the 404, 4xx
//! and soft-404 addresses the scan found (the ones its redirect files name), sent with the
//! site's own key. Bing, Yandex and the other engines taking part then drop them sooner; Google
//! does not take part.

use octopuson_core::http::HttpTransport;
use octopuson_indexnow::{IndexNowError, KeyFile};
use serde::Serialize;

use crate::{FinderError, FinderWorkspace};

impl From<IndexNowError> for FinderError {
    fn from(error: IndexNowError) -> Self {
        Self::IndexNow(error.to_string())
    }
}

/// What sending a scan's dead pages did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IndexNowSent {
    /// Addresses sent.
    pub sent: usize,
    /// Requests made (one per host and per 10,000 addresses).
    pub requests: usize,
    /// An engine is still checking the key (202).
    pub pending: bool,
    /// Hosts the addresses were sent for.
    pub hosts: Vec<String>,
}

/// What the scan's site serves at the key's address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IndexNowKeyCheck {
    /// The host asked.
    pub host: String,
    /// The key file's address.
    pub key_url: String,
    /// What it holds.
    pub file: KeyFile,
}

impl FinderWorkspace {
    /// The dead pages of a scan IndexNow is told about.
    ///
    /// # Errors
    /// Returns an error if the scan cannot be read.
    pub fn indexnow_urls(&self, id: &str) -> Result<Vec<String>, FinderError> {
        let (_, _, rows) = self.store().load_all_rows(id)?;
        Ok(crate::compare::gone_urls(&rows))
    }

    /// Sends a scan's dead pages to IndexNow with the site's `key`.
    ///
    /// # Errors
    /// Returns an error if the scan cannot be read, it has no dead pages, or IndexNow refuses.
    pub fn submit_indexnow(&self, id: &str, key: &str) -> Result<IndexNowSent, FinderError> {
        let transport = self.api_transport(std::time::Duration::from_secs(30))?;
        self.submit_indexnow_with(id, key, &transport)
    }

    /// [`Self::submit_indexnow`] over `transport` (tests, embedding).
    ///
    /// # Errors
    /// As [`Self::submit_indexnow`].
    pub fn submit_indexnow_with(
        &self,
        id: &str,
        key: &str,
        transport: &dyn HttpTransport,
    ) -> Result<IndexNowSent, FinderError> {
        let (_, meta, rows) = self.store().load_all_rows(id)?;
        let urls = crate::compare::gone_urls(&rows);
        let (hosts, _) = octopuson_indexnow::by_host(&meta.domain, &urls);
        if hosts.is_empty() {
            return Err(FinderError::IndexNow(
                "the scan found no dead page to send".to_owned(),
            ));
        }
        let mut sent = IndexNowSent {
            sent: 0,
            requests: 0,
            pending: false,
            hosts: Vec::new(),
        };
        for (host, urls) in hosts {
            let done = octopuson_indexnow::submit(transport, &host, key, &urls)?;
            sent.sent += done.sent;
            sent.requests += done.requests;
            sent.pending |= done.pending;
            sent.hosts.push(host);
        }
        Ok(sent)
    }

    /// Reads the key file on the scan's host (or `host`, one of its subdomains).
    ///
    /// # Errors
    /// Returns an error if the scan cannot be read, the key is not valid or `host` is another
    /// site.
    pub fn check_indexnow_key(
        &self,
        id: &str,
        key: &str,
        host: Option<&str>,
    ) -> Result<IndexNowKeyCheck, FinderError> {
        let transport = self.api_transport(std::time::Duration::from_secs(15))?;
        self.check_indexnow_key_with(id, key, host, &transport)
    }

    /// [`Self::check_indexnow_key`] over `transport` (tests, embedding).
    ///
    /// # Errors
    /// As [`Self::check_indexnow_key`].
    pub fn check_indexnow_key_with(
        &self,
        id: &str,
        key: &str,
        host: Option<&str>,
        transport: &dyn HttpTransport,
    ) -> Result<IndexNowKeyCheck, FinderError> {
        if !octopuson_indexnow::valid_key(key) {
            return Err(FinderError::IndexNow(
                "the key is 8–128 letters, digits or dashes".to_owned(),
            ));
        }
        let (_, meta, _) = self.store().load_all_rows(id)?;
        let domain = meta.domain.trim_start_matches("www.").to_ascii_lowercase();
        let host = host
            .map(|host| host.trim().to_ascii_lowercase())
            .filter(|host| !host.is_empty())
            .unwrap_or_else(|| meta.domain.to_ascii_lowercase());
        if host != domain && !host.ends_with(&format!(".{domain}")) {
            return Err(FinderError::IndexNow(format!(
                "`{host}` is not a host of {domain}"
            )));
        }
        Ok(IndexNowKeyCheck {
            key_url: octopuson_indexnow::key_location(&host, key),
            file: octopuson_indexnow::check_key_file(transport, &host, key),
            host,
        })
    }
}

#[cfg(test)]
mod tests {
    use octopuson_core::http::testing::FakeTransport;
    use serde_json::Value;

    use crate::{FinderError, FinderWorkspace, FindingCategory, KeyFile, ScanConfig, VerifiedUrl};

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    fn row(url: &str, category: FindingCategory) -> VerifiedUrl {
        VerifiedUrl {
            url: url.to_owned(),
            engines: "serper".to_owned(),
            serp_title: String::new(),
            serp_snippet: String::new(),
            found_by_query: "site:acme.com".to_owned(),
            initial_status: 404,
            final_status: 404,
            redirect_hops: 0,
            final_url: url.to_owned(),
            response_time_ms: 10,
            content_type: "text/html".to_owned(),
            live_title: String::new(),
            h1: String::new(),
            word_count: 0,
            canonical: String::new(),
            noindex: false,
            category,
            reason: String::new(),
            suggested_target: String::new(),
            error_message: String::new(),
        }
    }

    fn scan(rows: &[VerifiedUrl]) -> (tempfile::TempDir, FinderWorkspace, String) {
        let temp = tempfile::tempdir().unwrap();
        let ws = FinderWorkspace::resolve(Some(temp.path().to_path_buf())).unwrap();
        let config = ScanConfig {
            domain: "acme.com".to_owned(),
            ..ScanConfig::default()
        };
        let (id, dir, meta) = ws.store().reserve_scan("acme.com", &config).unwrap();
        ws.store()
            .finish_scan(&dir, meta, "completed", 4, 2, rows)
            .unwrap();
        (temp, ws, id)
    }

    #[test]
    fn a_scans_dead_pages_go_to_indexnow_by_host() {
        let (_temp, ws, id) = scan(&[
            row("https://acme.com/eski-urun", FindingCategory::Error404),
            row("https://www.acme.com/kampanya", FindingCategory::Soft404),
            row("https://acme.com/", FindingCategory::Error404),
            row("https://acme.com/yasayan", FindingCategory::Healthy200),
        ]);
        assert_eq!(
            ws.indexnow_urls(&id).unwrap(),
            vec![
                "https://acme.com/eski-urun".to_owned(),
                "https://www.acme.com/kampanya".to_owned()
            ]
        );
        let transport = FakeTransport::new().reply(200, "").reply(202, "");
        let sent = ws.submit_indexnow_with(&id, KEY, &transport).unwrap();
        assert_eq!(sent.sent, 2);
        assert_eq!(sent.requests, 2);
        assert!(sent.pending);
        assert_eq!(
            sent.hosts,
            vec!["acme.com".to_owned(), "www.acme.com".to_owned()]
        );
        let body: Value =
            serde_json::from_slice(transport.requests()[0].body.as_deref().unwrap()).unwrap();
        assert_eq!(
            body["urlList"],
            serde_json::json!(["https://acme.com/eski-urun"])
        );
        assert_eq!(body["keyLocation"], format!("https://acme.com/{KEY}.txt"));

        let refused = FakeTransport::new().reply(403, "");
        assert!(matches!(
            ws.submit_indexnow_with(&id, KEY, &refused),
            Err(FinderError::IndexNow(_))
        ));
    }

    #[test]
    fn the_key_file_is_checked_on_the_scans_site_only() {
        let (_temp, ws, id) = scan(&[row("https://acme.com/a", FindingCategory::Error404)]);
        let transport = FakeTransport::new().reply(200, KEY);
        let check = ws
            .check_indexnow_key_with(&id, KEY, None, &transport)
            .unwrap();
        assert_eq!(check.file, KeyFile::Found);
        assert_eq!(check.key_url, format!("https://acme.com/{KEY}.txt"));
        assert!(
            ws.check_indexnow_key_with(&id, KEY, Some("evil.com"), &transport)
                .is_err()
        );
        assert!(
            ws.check_indexnow_key_with(&id, "bad key", None, &transport)
                .is_err()
        );

        let (_empty_temp, empty, empty_id) =
            scan(&[row("https://acme.com/live", FindingCategory::Healthy200)]);
        assert!(matches!(
            empty.submit_indexnow_with(&empty_id, KEY, &FakeTransport::new()),
            Err(FinderError::IndexNow(_))
        ));
    }
}
