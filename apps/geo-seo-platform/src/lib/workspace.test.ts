import { describe, expect, it } from "vitest";
import { canManage, canSpend, canWork, workspaceLabel } from "./workspace";

describe("workspace roles", () => {
  it("lets each role do what the server allows", () => {
    expect([canWork("owner"), canWork("admin"), canWork("editor"), canWork("viewer"), canWork("client")]).toEqual([true, true, true, false, false]);
    expect([canSpend("editor"), canSpend("viewer")]).toEqual([true, false]);
    expect([canManage("owner"), canManage("admin"), canManage("editor")]).toEqual([true, true, false]);
  });

  it("names a workspace by its team name or its owner", () => {
    const t = (key: string, values?: Record<string, string | number>) => `${key}:${values?.email ?? ""}`;
    expect(workspaceLabel({ name: "Ajans", owner_email: "a@b.c", personal: false }, t)).toBe("Ajans");
    expect(workspaceLabel({ name: null, owner_email: "a@b.c", personal: false }, t)).toBe("teams.unnamed:a@b.c");
    expect(workspaceLabel({ name: null, owner_email: "me@b.c", personal: true }, t)).toBe("teams.ownWorkspace:");
  });
});
