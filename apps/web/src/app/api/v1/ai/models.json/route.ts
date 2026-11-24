import crypto from "node:crypto";
import { NextResponse } from "next/server";

import catalog from "@/lib/ai-models.catalog.json";

const PAYLOAD = JSON.stringify(catalog);
const ETAG = `W/"${crypto.createHash("sha256").update(PAYLOAD).digest("hex").slice(0, 24)}"`;

const COMMON_HEADERS = {
  "content-type": "application/json; charset=utf-8",
  etag: ETAG,
  "cache-control": "public, max-age=1800, stale-while-revalidate=86400",
  "access-control-allow-origin": "*",
  "x-octopuson-catalog-version": String(catalog.catalogVersion ?? "1"),
};

export async function GET(request: Request): Promise<Response> {
  const ifNoneMatch = request.headers.get("if-none-match")?.trim();
  if (ifNoneMatch && (ifNoneMatch === ETAG || ifNoneMatch === ETAG.replace(/^W\//, ""))) {
    return new NextResponse(null, { status: 304, headers: COMMON_HEADERS });
  }
  return new NextResponse(PAYLOAD, { status: 200, headers: COMMON_HEADERS });
}

export async function HEAD(): Promise<Response> {
  return new NextResponse(null, { status: 200, headers: COMMON_HEADERS });
}
