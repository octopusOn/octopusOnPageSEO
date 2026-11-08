import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import type { Job } from "../api/types";
import { JobCard } from "./JobCard";

const base: Job = {
  id: "job-1",
  kind: "analysis",
  label: "türk kahvesi",
  engine: "google",
  status: "running",
  step: "crawl",
  done: 4,
  total: 10,
  started_at: 0,
  revision: 3,
};
const render = (job: Job) => renderToStaticMarkup(<JobCard job={job} onStop={() => {}} />);

it("shows crawl progress with a stop button", () => {
  const html = render(base);
  expect(html).toContain("Sıralanan sayfalar taranıyor · 4/10");
  expect(html).toContain("width:40%");
  expect(html).toContain("Durdur");
});

it("names the result page being read", () => {
  const html = render({ ...base, step: "page", detail: "serper:2/3", done: 0, total: 0 });
  expect(html).toContain("2. sonuç sayfası okunuyor");
  expect(html).toContain("indeterminate");
});

it("lists the sources tried when a search fails", () => {
  const html = render({
    ...base,
    status: "failed",
    error: "no provider returned results",
    attempts: [
      { provider: "serper", outcome: "skipped", message: "no API key" },
      { provider: "dataforseo", outcome: { failed: "quota" } },
    ],
  });
  expect(html).toContain('role="alert"');
  expect(html).toContain("serper");
  expect(html).toContain("atlandı · no API key");
  expect(html).toContain("quota");
});
