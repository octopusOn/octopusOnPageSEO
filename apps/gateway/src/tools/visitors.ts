// How many free searches each visitor used today. Kept in memory only, under a digest of the
// address with a salt that changes every UTC day: no address is stored, and nothing outlives
// the day (a restart forgets the counts too; the daily budget still caps the cost).

import { createHash, randomBytes } from "node:crypto";

/** Expands an IPv6 address to its eight groups, or null when it is not one. */
function groupsOf(address: string): string[] | null {
  const halves = address.split("::");
  if (halves.length > 2) return null;
  const head = halves[0] ? halves[0].split(":") : [];
  const tail = halves.length === 2 && halves[1] ? halves[1].split(":") : [];
  const missing = 8 - head.length - tail.length;
  if (halves.length === 2 ? missing < 1 : missing !== 0) return null;
  const groups = [...head, ...Array<string>(halves.length === 2 ? missing : 0).fill("0"), ...tail];
  return groups.every((group) => /^[0-9a-f]{1,4}$/i.test(group)) ? groups.map((group) => group.toLowerCase().padStart(4, "0")) : null;
}

/**
 * The visitor an address belongs to: an IPv4 address itself, an IPv6 address by its /64 network
 * (one home or phone holds a whole /64).
 */
export function visitorOf(address: string): string {
  const plain = address.trim().replace(/^\[|\]$/g, "").replace(/%.*$/, "");
  const mapped = /^::ffff:(\d{1,3}(?:\.\d{1,3}){3})$/i.exec(plain);
  if (mapped) return mapped[1]!;
  if (!plain.includes(":")) return plain;
  const groups = groupsOf(plain);
  return groups ? `${groups.slice(0, 4).join(":")}::/64` : plain.toLowerCase();
}

const DAY_MS = 86_400_000;

export class VisitorCounts {
  readonly #now: () => number;
  #day = -1;
  #salt = randomBytes(16);
  readonly #used = new Map<string, number>();

  constructor(now: () => number = Date.now) {
    this.#now = now;
  }

  #key(address: string): string {
    const day = Math.floor(this.#now() / DAY_MS);
    if (day !== this.#day) {
      this.#day = day;
      this.#salt = randomBytes(16);
      this.#used.clear();
    }
    return createHash("sha256").update(this.#salt).update(visitorOf(address)).digest("base64url");
  }

  /** Searches the visitor used today. */
  used(address: string): number {
    return this.#used.get(this.#key(address)) ?? 0;
  }

  /** Takes one of the visitor's searches: false when the `perDay` are used. */
  take(address: string, perDay: number): boolean {
    const key = this.#key(address);
    const used = this.#used.get(key) ?? 0;
    if (used >= perDay) return false;
    this.#used.set(key, used + 1);
    return true;
  }

  /** Gives a search back (our side failed, not the visitor). */
  giveBack(address: string): void {
    const key = this.#key(address);
    const used = this.#used.get(key) ?? 0;
    if (used <= 1) this.#used.delete(key);
    else this.#used.set(key, used - 1);
  }

  /** Seconds until the counts start again (the next UTC midnight). */
  resetsIn(): number {
    const now = this.#now();
    return Math.max(1, Math.ceil(((Math.floor(now / DAY_MS) + 1) * DAY_MS - now) / 1000));
  }
}
