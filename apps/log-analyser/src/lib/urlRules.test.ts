import { describe, expect, it } from "vitest";

import { compileRule, editRule, escapeRegex, parseRule } from "./urlRules";

describe("URL rules", () => {
  it("compile plain choices to regular expressions", () => {
    expect(compileRule({ kind: "starts", value: "/blog/", exts: [] })).toBe("^/blog/");
    expect(compileRule({ kind: "contains", value: "?sort=", exts: [] })).toBe("\\?sort=");
    expect(compileRule({ kind: "ends", value: ".pdf", exts: [] })).toBe("\\.pdf$");
    expect(compileRule({ kind: "exact", value: "/", exts: [] })).toBe("^/$");
    expect(compileRule({ kind: "ext", value: "", exts: [".CSS", "js", "js", "bad ext"] })).toBe("\\.(CSS|js)(\\?|$)");
    expect(compileRule({ kind: "ext", value: "", exts: ["pdf"] })).toBe("\\.pdf(\\?|$)");
    expect(compileRule({ kind: "starts", value: "  ", exts: [] })).toBe("");
  });

  it("read stored expressions back as rules", () => {
    expect(parseRule("^/blog/")).toMatchObject({ kind: "starts", value: "/blog/" });
    expect(parseRule("\\.(css|js)$")).toMatchObject({ kind: "ext", exts: ["css", "js"] });
    expect(parseRule("\\.pdf(\\?|$)")).toMatchObject({ kind: "ext", exts: ["pdf"] });
    expect(parseRule("^/wp-admin/$")).toMatchObject({ kind: "exact", value: "/wp-admin/" });
    expect(parseRule("\\?replytocom=")).toMatchObject({ kind: "contains", value: "?replytocom=" });
    expect(parseRule("feed/$")).toMatchObject({ kind: "ends", value: "feed/" });
    expect(parseRule("^/(en|de)/")).toMatchObject({ kind: "regex", value: "^/(en|de)/" });
    expect(parseRule("\\d+$")).toMatchObject({ kind: "regex" });
  });

  it("keep the stored text of rules that are not edited", () => {
    expect(parseRule("\\.(css|js)$").raw).toBe("\\.(css|js)$");
    expect(editRule(parseRule("^/blog/"), { value: "/news/" }).raw).toBe("^/news/");
  });

  it("round-trip every rule kind", () => {
    for (const value of ["/blog/", "a.b?c=(d)", "/ü/"]) {
      for (const kind of ["starts", "contains", "ends", "exact"] as const) {
        expect(parseRule(compileRule({ kind, value, exts: [] }))).toMatchObject({ kind, value });
      }
    }
    expect(escapeRegex("a.b*c")).toBe("a\\.b\\*c");
  });
});
