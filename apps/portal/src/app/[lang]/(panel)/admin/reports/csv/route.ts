// Admin CSV export of Token Cost & Profit/Loss breakdown (by connector, model, and day).

import { pnlByConnector, pnlByDay, pnlByModel } from "@octopusseo/cloud-core";
import { NextResponse, type NextRequest } from "next/server";

import { db } from "@/lib/db";
import { currentUser } from "@/lib/session";

const ALLOWED_DAYS = new Set(["1", "7", "30", "90", "all"]);

function cell(value: unknown): string {
  const text = value === null || value === undefined ? "" : String(value);
  const safe = /^[=+\-@\t\r]/.test(text) ? `'${text}` : text;
  return /[";\n,]/.test(safe) ? `"${safe.replace(/"/g, '""')}"` : safe;
}

const usd = (micros: number) => (micros / 1_000_000).toFixed(6);

export async function GET(request: NextRequest): Promise<Response> {
  const user = await currentUser();
  if (!user || user.role !== "admin" || !user.twoFactorEnabled) return new NextResponse(null, { status: 404 });

  const rawDays = request.nextUrl.searchParams.get("days") ?? "30";
  const daysKey = ALLOWED_DAYS.has(rawDays) ? rawDays : "30";
  const connectorId = request.nextUrl.searchParams.get("connector")?.trim() || null;
  const since = daysKey === "all" ? null : new Date(Date.now() - Number(daysKey) * 86_400_000);
  const filter = { since, connectorId };

  const [byConnector, byModel, byDay] = await Promise.all([
    pnlByConnector(db(), filter),
    pnlByModel(db(), filter),
    pnlByDay(db(), filter),
  ]);

  const header = [
    "section",
    "key",
    "subkey",
    "requests",
    "failures",
    "input_tokens",
    "output_tokens",
    "cache_tokens",
    "total_tokens",
    "billable_units",
    "upstream_cost_usd",
    "charged_usd",
    "net_profit_usd",
    "margin_pct",
  ];

  const lines: string[] = [];
  for (const r of byConnector) {
    lines.push(
      [
        "connector",
        r.connectorId,
        "",
        r.requests,
        r.failures,
        r.inputTokens,
        r.outputTokens,
        r.cacheReadTokens + r.cacheWriteTokens,
        r.totalTokens,
        r.billableUnits,
        usd(r.upstreamMicros),
        usd(r.chargedMicros),
        usd(r.marginMicros),
        r.marginPct === null ? "" : r.marginPct.toFixed(2),
      ]
        .map(cell)
        .join(","),
    );
  }
  for (const r of byModel) {
    lines.push(
      [
        "model",
        r.connectorId,
        r.model,
        r.requests,
        r.failures,
        r.inputTokens,
        r.outputTokens,
        r.cacheReadTokens + r.cacheWriteTokens,
        r.totalTokens,
        0,
        usd(r.upstreamMicros),
        usd(r.chargedMicros),
        usd(r.marginMicros),
        r.marginPct === null ? "" : r.marginPct.toFixed(2),
      ]
        .map(cell)
        .join(","),
    );
  }
  for (const r of byDay) {
    lines.push(
      [
        "day",
        r.day,
        connectorId ?? "all",
        r.requests,
        r.failures,
        "",
        "",
        "",
        r.totalTokens,
        "",
        usd(r.upstreamMicros),
        usd(r.chargedMicros),
        usd(r.marginMicros),
        "",
      ]
        .map(cell)
        .join(","),
    );
  }

  const stamp = new Date().toISOString().slice(0, 10);
  const tag = connectorId ? `${daysKey}d-${connectorId.replace(/[^a-z0-9-]/gi, "")}` : `${daysKey}d`;
  return new NextResponse(`\uFEFF${[header.join(","), ...lines].join("\r\n")}\r\n`, {
    headers: {
      "content-type": "text/csv; charset=utf-8",
      "content-disposition": `attachment; filename="octopuson-pnl-${tag}-${stamp}.csv"`,
      "cache-control": "no-store",
    },
  });
}
