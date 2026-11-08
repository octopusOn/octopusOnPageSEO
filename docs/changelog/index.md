# OctopusOn Index Checker changelog

All notable changes, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the program uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Removed

- **Free search engines:** the free Google, Yandex, Bing and DuckDuckGo `site:` searches, which ran in a browser window, are gone (ADR 0086). `site:` searches run through Serper and SerpApi (your own key or OctopusOn SEO credits), Google Custom Search and Yandex XML. Sitemaps, Wayback, Common Crawl and URL lists stay. The CLI's `--engines` option is gone.

### Changed

- A scan needs at least one source that finds URLs: a search API, sitemaps or pasted URLs (Wayback and Common Crawl only mark URLs found otherwise). Without one, it is not started. Old scans, and the URLs the free engines found in them, stay as they are.

## [0.1.0] - 2026-10-18

### Changed

- OctopusOn names for crates, packages and folders (ADR 0076) (c7d442e)
