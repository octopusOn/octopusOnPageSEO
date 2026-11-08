# OctopusOn SEO Keyword Research changelog

All notable changes, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the program uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Removed

- **Browser mode for result pages:** result pages come only from DataForSEO, Serper, SerpApi and the Yandex Search API, on your own key or OctopusOn SEO credits (ADR 0086). The Browser mode panel on Sources, its settings, the check-page (CAPTCHA) waits and the CLI's `browser` command are gone.

### Changed

- Saved result-page chains that listed the browser drop it and use the APIs. Result pages fetched before stay. The free Google and Yandex suggestion endpoints are unchanged.

## [0.1.0] - 2026-10-18

### Changed

- OctopusOn names for crates, packages and folders (ADR 0076) (c7d442e)
