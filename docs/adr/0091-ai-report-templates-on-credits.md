# ADR 0091 — AI report templates on credits, and templates in the account

- Status: accepted
- Date: 2026-11-11
- Builds on: the credits gateway (docs/cloud.md), the Log Analyser's filter cards (form controls over the query language), ADR 0079 (cache rules per route).

## Context
The owner asked that people with OctopusOn SEO credits can describe a report in plain words and get a ready template, for example "Google ve Yandex'in en çok geldiği 410 linkleri göster". The Log Analyser's filter cards already show a query as form controls, so a template written by a model can be shown, checked and edited like any other.

The gateway sold no AI model on credits. Its connectors are raw passthroughs: an app may send any request a connector's routes allow. The DataForSEO connector's LLM Responses route takes at most 500 characters of question and of system message, and does not constrain the answer's shape, so the field list and the output format do not fit. The GEO-SEO Platform's AI features use the person's own key.

## Decision
The owner chose these on 2026-11-11:
- **Model: Claude Opus 5.5.**
- **Price by token use**, not a fixed price per request.
- **Templates kept in the account.**
- **No charge for an answer the program cannot use.**

- **A server-side endpoint, never a raw passthrough.** `POST /v1/ai/log-template` (signed in) takes `{ prompt, language, bots }`: at most 600 characters, and the program's bot catalog so the model knows the ids. No log data is sent, only the request and the catalog.
  - **The call.** The gateway holds the instructions and the answer's JSON schema, which is the filter form's own shape (rows of field, operator and values, plus group, metrics, sort and limit). It asks Claude with the official SDK (`@anthropic-ai/sdk`):
    - structured output;
    - effort `low`;
    - the instructions cached;
    - at most 8,000 output tokens;
    - the server-side refusal fallback (`fallbacks: "default"`).
  - **Checking.** The gateway checks the answer against the filter form's rules: known fields, an operator each field takes, values of the right kind, known grouping keys and metrics, sort keys among the result columns.
  - **Reading it back.** The program turns the answer into query text with `formToText` and reads it back with its parser.
  - **Availability.** `GET /v1/ai/log-template` says whether it is open, about what a template costs (4,000 input and 1,500 output tokens) and the most it can cost.
- **A server-only connector `anthropic`.** It holds our key, the on/off switch, the limits (10 a minute, 2 at once, 120 s, 64 KB) and the prices.
  - **Not forwardable.** It is marked `server_only`: `/v1/p/anthropic/…` answers 403 and the catalog leaves it out. A token-priced connector must be server-only; the schema refuses anything else.
  - **Seeded as a draft.** Its terms are unconfirmed. It is activated in the admin panel once our key is entered and Anthropic's terms and the privacy text are settled.
- **Token pricing.** A new cost mode, `tokens`, prices an Anthropic Messages answer per model from `usage`, at US dollars per million tokens for input, output, cache writes and cache reads.
  - **Fallbacks.** Each sampling in `usage.iterations` (a declined attempt and the fallback model's answer) is priced at its own model's rates.
  - **Unlisted models.** A model the table does not name takes the `default` rates.
  - **Seeded rates.** Opus 5.5 is $4 / $20, cache writes $5, cache reads $0.20.
  - **Charge.** The usual markup applies. The usual hold (0.30 USD) is reserved first, then settled at the real charge. The device's monthly cap and the account's daily limit apply as for forwarded requests.
- **Unusable answers are free.** These answers charge nothing:
  - a refusal;
  - a cut-off answer;
  - an answer the check refuses;
  - a request the model marks as not answerable from logs (with its own explanation);
  - a failure or a timeout.

  Their usage rows keep the real upstream cost with `charged_micros` 0, status 422 for unusable answers. An account gets at most 20 uncharged unusable answers a day, then requests wait for the next UTC day. This keeps "free when unusable" from becoming free use of the model.
- **Templates in the account.** The `account_templates` table (migration `0006_account_templates`) keeps templates by account and program (only `log-analyser` for now). Each has a name, a description, the request it was written from and the query text. There are at most 200 per program, with unique names.
  - **Routes.** `GET /v1/templates/<app>` lists them, `POST` keeps one (an existing name is replaced only with `overwrite`) and `POST /v1/templates/<app>/remove` forgets one. They are free, and only GET and POST are used, as the programs' HTTP clients send no other methods.
  - **Deleting an account** deletes its templates.
- **The Log Analyser.**
  - **The AI box.** Reports has a "Template with AI" box with the estimated price. When signed out it shows a connect button instead.
  - **A written template** fills the filter cards and runs. A date in the template replaces the date picker's.
  - **Results and errors.** The box shows what was charged, Claude's note and a "Save to account" button. Unusable answers, missing credits and a closed feature each get their own message.
  - **Side list and saving.** The side list has "Account templates". The save dialog asks whether to keep a query on this computer or in the account.

## Consequences
- **Privacy.** What people type into the AI box and the bot catalog are sent to Anthropic through our gateway. The privacy text must name Anthropic as a processor before the connector is activated (left to the owner).
- **Cost.** A typical template costs about $0.04 upstream, roughly 50 credits with the markup, and at most the hold.
- **Uncharged answers.** These cost us up to 20 answers per account a day. The admin margin report shows them, because their upstream cost is kept.
- **Moving to another provider or model.** This needs a new rates entry and possibly a new endpoint. The `tokens` mode reads Anthropic's usage format only.
- **Account templates are per account, not per team.** The credits accounts have no teams. Sharing them with a team can come later.
