// Gateway settings from the environment.

import { masterKey } from "@octopusseo/cloud-core";

import { DEFAULT_TOOLS_ORIGINS, type ToolsConfig } from "./tools/routes.ts";
import { TURNSTILE_VERIFY_URL } from "./tools/turnstile.ts";

export interface GatewayConfig {
  databaseUrl: string;
  /** Opens our sealed provider credentials and device tokens. */
  masterKey: Buffer;
  /** The address to listen on: the loopback by default, where nginx in front reaches it. */
  host: string;
  port: number;
  /** Where people approve device sign-ins (`/cihaz` is appended). */
  portalUrl: string;
  /** Read the client address from the proxy's X-Forwarded-For (nginx in front). */
  trustProxy: boolean;
  /** How often connector and settings changes from the admin panel are picked up. */
  refreshSeconds: number;
  /** The website's free tools: allowed origins and the Turnstile secret (ADR 0088). */
  tools: ToolsConfig;
}

/** `TOOLS_ORIGINS`: comma-separated https origins (http only for the loopback, when trying it). */
function origins(value: string | undefined): string[] {
  if (!value?.trim()) return DEFAULT_TOOLS_ORIGINS;
  return value.split(",").map((entry) => {
    const url = new URL(entry.trim());
    const local = url.hostname === "localhost" || url.hostname === "127.0.0.1";
    if (url.protocol !== "https:" && !(local && url.protocol === "http:")) throw new Error(`TOOLS_ORIGINS: ${entry} is not an https origin`);
    return url.origin;
  });
}

export function readConfig(env: NodeJS.ProcessEnv = process.env): GatewayConfig {
  const databaseUrl = env.DATABASE_URL;
  if (!databaseUrl) throw new Error("DATABASE_URL is not set");
  const port = Number(env.PORT ?? 8787);
  if (!Number.isInteger(port) || port < 1 || port > 65_535) throw new Error(`invalid PORT ${env.PORT}`);
  const refreshSeconds = Number(env.CONNECTOR_REFRESH_SECONDS ?? 10);
  return {
    databaseUrl,
    masterKey: masterKey(env.OCTOPUS_MASTER_KEY),
    host: env.HOST || "127.0.0.1",
    port,
    portalUrl: (env.PORTAL_URL ?? "https://my.octopuson.com").replace(/\/+$/, ""),
    trustProxy: env.TRUST_PROXY === "1" || env.TRUST_PROXY === "true",
    refreshSeconds: Number.isFinite(refreshSeconds) && refreshSeconds > 0 ? refreshSeconds : 10,
    tools: {
      origins: origins(env.TOOLS_ORIGINS),
      turnstileSecret: env.TURNSTILE_SECRET?.trim() || null,
      turnstileUrl: env.TURNSTILE_VERIFY_URL?.trim() || TURNSTILE_VERIFY_URL,
    },
  };
}
