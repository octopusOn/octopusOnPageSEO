import { describe, expect, it } from "vitest";

import { defaultMarket, difficultyLevel, hoursLeft, isTool, isWebUrl, looksSendable, marketName, platformLink, problemText, shortUrl } from "./tools";

describe("free tools", () => {
  it("knows its tools and starts from the page's country", () => {
    expect(isTool("serp")).toBe(true);
    expect(isTool("whois")).toBe(false);
    expect(defaultMarket("tr")).toBe("tr");
    expect(defaultMarket("de")).toBe("de");
    expect(defaultMarket("en")).toBe("us");
    expect(marketName("de", "tr-TR")).toBe("Almanya");
  });

  it("checks what a visitor typed before sending it", () => {
    expect(looksSendable("keyword", " kahve makinesi ")).toBe(true);
    expect(looksSendable("keyword", "   ")).toBe(false);
    expect(looksSendable("keyword", "x".repeat(81))).toBe(false);
    expect(looksSendable("backlinks", "https://www.example.com/page")).toBe(true);
    expect(looksSendable("traffic", "example")).toBe(false);
    expect(looksSendable("backlinks", "example .com")).toBe(false);
  });

  it("turns the gateway's refusals into the page's texts", () => {
    expect(problemText("visitor_limit", "keyword")).toBe("limitReached");
    expect(problemText("budget_reached", "serp")).toBe("budgetReached");
    expect(problemText("invalid_query", "backlinks")).toBe("invalidDomain");
    expect(problemText("invalid_query", "keyword")).toBe("invalidKeyword");
    expect(problemText("not_configured", "keyword")).toBe("closed");
    expect(problemText(undefined, "keyword")).toBe("failed");
    expect(hoursLeft(3 * 3600 + 1)).toBe(4);
    expect(hoursLeft(null)).toBe(1);
  });

  it("opens the same question in GEO-SEO Platform", () => {
    expect(platformLink("https://app.octopuson.com/", "keyword", "kahve makinesi", "tr")).toBe("https://app.octopuson.com/#/keywords?keyword=kahve+makinesi&market=tr-tr");
    expect(platformLink("https://app.octopuson.com", "serp", "kahve", "de")).toBe("https://app.octopuson.com/#/keywords?keyword=kahve&tab=serp&market=de-de");
    expect(platformLink("https://app.octopuson.com", "backlinks", "example.com", "tr")).toBe("https://app.octopuson.com/#/backlinks?domain=example.com");
    expect(platformLink("https://app.octopuson.com", "traffic", "example.com", "gb")).toBe("https://app.octopuson.com/#/overview?domain=example.com&market=gb-en");
  });

  it("names difficulty and keeps only web links", () => {
    expect([difficultyLevel(12), difficultyLevel(45), difficultyLevel(60), difficultyLevel(85), difficultyLevel(null)]).toEqual(["easy", "medium", "hard", "veryHard", null]);
    expect(shortUrl("https://www.example.com/")).toBe("example.com");
    expect(isWebUrl("javascript:alert(1)")).toBe(false);
    expect(isWebUrl("https://example.com/a")).toBe(true);
  });
});
