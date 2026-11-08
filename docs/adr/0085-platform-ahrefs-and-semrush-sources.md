# ADR 0085 — GEO-SEO Platform: Ahrefs and Semrush as data sources

- Status: accepted
- Date: 2026-10-25

## Context
Every research report of the platform (Site Explorer, Keyword Explorer, backlinks, gap) came from DataForSEO. Agencies that already pay for Ahrefs or Semrush asked to see their own provider's numbers in the same pages. The owner chose two ways to pay, as for DataForSEO: the user's own key, and OctopusOn SEO credits.

Research on 2026-10-24 found:
- **Ahrefs API v3.**
  - Access comes with Lite and higher plans, through a Bearer key.
  - A request costs `max(50, rows × the fields' units)`: 1 unit a field, 5 or 10 for some. Ahrefs reports the units spent in `x-api-units-cost-total-actual`.
  - Queries about ahrefs.com, yep.com, firehose.com and the keywords `ahrefs`, `yep`, `firehose` are free.
  - The licence is for the subscriber's internal use (§12.4). Resale needs a written agreement (§12.7a).
- **Semrush API v3.**
  - Access needs the Business plan and units bought apart. The key goes in the `key` parameter.
  - Answers are `;`-separated CSV. A report is priced per line (10–80 units) or per request.
  - A request without `display_limit` is billed 10,000 lines. `ERROR 50 :: NOTHING FOUND` is free.
  - The terms forbid resale, keeping data longer than a month, and giving Semrush output to an AI.

## Decision
- **Two clients, read into the platform's own types.**
  - `crates/octopuson-ahrefs`: JSON and `select`. The `where` filter comes from the platform's `ListQuery`; Ahrefs has no offset.
  - `crates/octopuson-semrush`: CSV with every column quoted (`export_escape=1`), read by the column codes asked for. Columns left out are read by their titles. `display_filter`, `display_sort` and `display_offset` come from `ListQuery`.
  - Both read into `octopuson-dataforseo`'s types (`DomainOverview`, `RankedKeywords`, `KeywordList`, `SerpPage`, `Summary`, `BacklinkRow`, `GapMatrix` …), so pages change little. The keyword matrix is built from any source's lists (`gap::matrix_from_ranked`).
- **What each source gives.**
  - Site Explorer: summary, history, keywords, pages, competitors. Ahrefs has no paid keywords.
  - Keyword Explorer: overview, ideas, related, suggestions, SERP.
  - Backlinks: summary, backlinks, referring domains, anchors, history.
  - Gap: the keyword matrix. Semrush compares up to four competitors in one `domain_domains` request.
  - Other reports answer `unsupported`; the page offers to switch to DataForSEO.
- **Questions of one or two requests** (`unit_sources.rs`).
  - Ahrefs' overview is its numbers plus its position bands. Its link summary is its stats plus the Domain Rating. These are asked and kept together as one answer.
  - Tasks hold relative dates (`today`, `today-30`), so a kept answer's key stays the same from day to day.
- **Units and price.**
  - The user sets the price of 1,000 units per source (`unit_prices`; defaults Ahrefs $0.65, Semrush $0.05).
  - Estimates carry `units`, and spending is recorded in dollars at that price.
  - Ahrefs' units come from its header. Semrush's are lines × the report's price.
  - Ahrefs' free test targets are estimated at 0.
  - `source_units` asks the free balance endpoints with the own key only.
- **Data rules.**
  - Answers are kept on this copy only (`travels: false`) and never take the gateway's shared cache (`no-cache`). Their longest lifetime is 30 days.
  - They do not feed metric history, ads, snapshots, reports, content briefs or AI writing.
  - The MCP tools take `provider: "ahrefs"`. They refuse Semrush, whose output may not go to an AI.
  - Pages credit the source ("Ahrefs data · Domain Rating by Ahrefs", "Semrush data"). Authority is named DR or AS instead of OA.
- **Credits stay locked.**
  - The gateway seeds `ahrefs` and `semrush` connectors as drafts with `terms.confirmed: false`, and their cache off.
  - Ahrefs is priced from its header (`cost.from: header`). Semrush is priced per CSV line by `type` (`cost.from: csv_lines`), with `text_error` for `ERROR nn`.
  - Catalog routes may require query values (`query: {type: [...]}`). The program checks them (`Route::allows`) and ignores a trailing slash, as the gateway does.
  - They can be activated only with the provider's written agreement, recorded by the owner.
- **The page.** A source picker sits beside the market on the four research pages. It shows when Ahrefs or Semrush can be used. The choice is kept in the address (`provider=`) and remembered per project.

## Consequences
- **Agencies can use the subscription they already pay for.** Ahrefs costs much more per row than DataForSEO (100 keywords ≈ 4,100 units ≈ $2.70 at Lite prices), and the price is shown before anything is bought.
- **Some numbers are missing.** Ahrefs counts the top 3 together and gives no movement. Semrush gives no position bands. Neither gives spam scores or broken links. Pages hide what a source does not give.
- **Filters reach fewer fields.** A filter a source cannot take is refused with a message. Ahrefs lists start at the first row: ask for more rows instead of paging.
- **Credits wait on the providers.** Nothing is sold until a written agreement exists. Activating then needs no program change.
