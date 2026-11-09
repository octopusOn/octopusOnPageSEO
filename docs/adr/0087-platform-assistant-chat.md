# ADR 0087 — An assistant to chat with inside the platform

- Status: accepted
- Date: 2026-11-09
- Builds on: ADR 0077 (the platform), the MCP server (`mcp/`), AI writing (ADR 0084) and the OpenAI-compatible writing server.

## Context
The platform already speaks to AI assistants from outside: Claude Desktop, ChatGPT or Cursor connect to its MCP server and read the project's data with about forty tools. Users without such an assistant, or who want the answer next to the data, have nothing inside the program. open-seo, which we compared ourselves with, has an in-app chat.

The pieces exist:
- the MCP tools, which call the program's own commands and never buy data silently;
- the writers of AI writing: the user's own Claude, ChatGPT or Gemini key, or an OpenAI-compatible server (OpenRouter, Ollama, LM Studio);
- the project memory, which every AI task carries.

## Decision
- **Who answers.** The same writers as AI writing: Claude, ChatGPT or Gemini on the user's own key, or the user's OpenAI-compatible server, with the model the project's AI settings chose. Perplexity is not offered (it always searches the web and takes no tools). There is no chat on credits yet, as there is no writing on credits.
- **What it can do.** The chat gets the MCP tools, with the same definitions and the same dispatch (`mcp::tools`). Its project is given, so `list_projects` is not offered. `allow_spend_usd` is taken out of every schema: the assistant cannot allow itself to spend.
- **What the user approves.** Before anything runs, the program decides:
  - a read-only tool runs at once; a read-only tool that answers `needs_approval` (paid data not kept) waits;
  - a tool that changes something (tracks keywords, writes the project memory, starts an audit, notifies IndexNow …) always waits.
  Waiting calls show as one card with each call, its price and the total: **Approve** runs them, with `allow_spend_usd` set to the price shown and nothing more; **Skip** tells the assistant the user declined. Monthly budgets apply as everywhere.
- **How a turn runs.** A message starts a job (`chat`) that asks the writer, runs the tools it calls and asks again, at most 8 rounds and 6 calls a round. Each round is a paid call of the writer's source, recorded with its cost. Tool answers are cut to 30,000 characters. The job can be stopped. A turn that waits for approval keeps the writer's own conversation (thinking, reasoning items, thought signatures), so the next job continues the same turn on the same writer and model.
- **What is kept.** A chat is one row of a new table `chats`: the project, a title (the first question), the messages (the user's text, the assistant's text, a line per tool call, the approvals with their prices, the cost of each turn) and, while one waits, the paused turn. Later turns get the earlier messages' text only, the last 24. A project keeps its 50 newest chats. Chats stay in the copy they were made in: they do not sync between the desktop and the web, and they are deleted with their project.
- **What the assistant is told.** The project (name, domain, market, competitors, brand names), the project memory, today's date, the language of the program's pages, and the rules: use tools for numbers and never invent them, reads are free, paid data and changes are asked by the program and not by the assistant, and keep answers short.
- **Prompt caching.** Claude's tools and instructions are marked for caching, so later rounds of a turn read them at a tenth of the price. Cache writes and reads are priced as Anthropic charges them.
- **Where.** An "Assistant" button on every project page opens a side panel (the whole screen on phones). It has the chats, a new chat, the writer, suggested first questions, the approval card and a stop button. Without a writer it explains the choices and opens Sources.
- **Semrush.** As on the MCP server, Semrush data is never given to the assistant (Semrush's licence).

## Consequences
- What an assistant can read in Claude Desktop it can now read inside the program, on the same rules.
- A question costs a few rounds of the chosen model. The tools are a large part of each request, so caching matters on Claude and the round limit keeps the worst case small.
- Chats on one copy are not seen on another. Syncing them can come later as a sync kind.
- Credits for the chat come with credits for writing.
