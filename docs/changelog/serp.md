# OctopusOn SERP Checker changelog

All notable changes, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the program uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Removed

- **Browser mode:** rankings no longer come from a Chrome or Edge window on your computer. They come only from APIs: Serper, DataForSEO, SerpApi, the Yandex Search API and your own providers, on your own key or OctopusOn SEO credits (ADR 0086). The Browser mode settings, the Reset browser profile button and the check-page (CAPTCHA) waits are gone.

### Changed

- Saved settings, projects and searches that listed the browser fall back to the API chain of their engine. Snapshots taken with the browser mode stay readable, and the parser selectors can still re-read their stored pages.

## [0.1.0] - 2026-10-18

### Changed

- OctopusOn names for crates, packages and folders (ADR 0076) (c7d442e)
