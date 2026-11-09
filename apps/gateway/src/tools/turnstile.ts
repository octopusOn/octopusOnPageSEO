// Cloudflare Turnstile: the website's widget gives the visitor a token, and we ask Cloudflare
// whether it is good, for our site and for this tool, before anything is paid.

export const TURNSTILE_VERIFY_URL = "https://challenges.cloudflare.com/turnstile/v0/siteverify";

export type TurnstileOutcome = "passed" | "failed" | "unreachable";

export async function verifyTurnstile(
  fetch: (request: Request) => Promise<Response>,
  check: { url: string; secret: string; token: string; address: string; hostnames: string[]; action: string },
): Promise<TurnstileOutcome> {
  if (!check.token || check.token.length > 2048) return "failed";
  const form = new URLSearchParams({ secret: check.secret, response: check.token });
  if (check.address && check.address !== "unknown") form.set("remoteip", check.address);
  let answer: { success?: unknown; hostname?: unknown; action?: unknown };
  try {
    const response = await fetch(
      new Request(check.url, {
        method: "POST",
        headers: { "content-type": "application/x-www-form-urlencoded" },
        body: form,
        signal: AbortSignal.timeout(10_000),
      }),
    );
    if (!response.ok) return "unreachable";
    answer = (await response.json()) as typeof answer;
  } catch {
    return "unreachable";
  }
  if (answer.success !== true) return "failed";
  if (typeof answer.hostname !== "string" || !check.hostnames.includes(answer.hostname)) return "failed";
  return answer.action === check.action ? "passed" : "failed";
}
