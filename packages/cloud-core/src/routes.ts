// Upstream paths: normalised strictly, then matched against a connector's allow and deny
// patterns. `*` matches one path segment, `**` any number of segments. A route can also name
// query values, for providers that pick the report by a parameter (Semrush's `type`).

/** What a request is checked against: a method, a path pattern and, optionally, query values. */
export interface RouteRule {
  method: string;
  path: string;
  /** Parameters the request must carry once, each with one of the listed values. */
  query?: Readonly<Record<string, readonly string[]>>;
}

/** A normalised path, or null for one that could escape its route. */
export function normalizePath(raw: string): string | null {
  if (!raw.startsWith("/") || raw.includes("\\") || raw.includes("//")) return null;
  // Encoded separators and dots could turn into `..` after decoding.
  if (/%2e|%2f|%5c|%00/i.test(raw)) return null;
  let decoded: string;
  try {
    decoded = decodeURIComponent(raw);
  } catch {
    return null;
  }
  const segments = decoded.split("/").slice(1);
  if (segments.some((segment) => segment === "." || segment === ".." || /[\u0000-\u001f]/.test(segment))) return null;
  return withoutSlash(decoded);
}

/** A path without its trailing slash (the root stays `/`). */
function withoutSlash(path: string): string {
  return path.length > 1 && path.endsWith("/") ? path.slice(0, -1) : path;
}

/** Whether a normalised path matches a pattern; a trailing slash on either does not count. */
export function matchesPattern(path: string, pattern: string): boolean {
  const parts = withoutSlash(path).split("/").slice(1);
  const wanted = withoutSlash(pattern).split("/").slice(1);
  const match = (i: number, j: number): boolean => {
    if (j === wanted.length) return i === parts.length;
    const piece = wanted[j]!;
    if (piece === "**") {
      for (let k = i; k <= parts.length; k += 1) if (match(k, j + 1)) return true;
      return false;
    }
    if (i === parts.length) return false;
    return glob(parts[i]!, piece) && match(i + 1, j + 1);
  };
  return match(0, 0);
}

/** One segment against a pattern segment where `*` matches any run of characters. */
function glob(segment: string, piece: string): boolean {
  if (piece === "*") return segment.length > 0;
  if (!piece.includes("*")) return segment === piece;
  const expression = new RegExp(`^${piece.split("*").map(escape).join("[^/]*")}$`);
  return expression.test(segment);
}

function escape(text: string): string {
  return text.replace(/[.+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * Whether a query carries each of a route's parameters exactly once with an allowed value. A
 * second spelling (`Type=`, `type[]=`) counts as a second value: the provider might read it
 * instead of the one checked.
 */
export function matchesQuery(search: URLSearchParams | undefined, wanted: RouteRule["query"]): boolean {
  if (!wanted) return true;
  const given = [...(search ?? [])];
  for (const [name, allowed] of Object.entries(wanted)) {
    const values = given.filter(([key]) => key.replace(/\[.*$/, "").toLowerCase() === name.toLowerCase());
    if (values.length !== 1 || values[0]![0] !== name || !allowed.includes(values[0]![1])) return false;
  }
  return true;
}

/** The first route a request matches. */
export function findRoute<Route extends RouteRule>(
  routes: readonly Route[],
  method: string,
  path: string,
  search?: URLSearchParams,
): Route | undefined {
  const wanted = method.toUpperCase();
  return routes.find((route) => route.method === wanted && matchesPattern(path, route.path) && matchesQuery(search, route.query));
}

/** Whether a method and path (and query) may pass: matched by a route and by no deny pattern. */
export function routeAllowed(
  routes: readonly RouteRule[],
  deny: readonly string[],
  method: string,
  path: string,
  search?: URLSearchParams,
): boolean {
  if (deny.some((pattern) => matchesPattern(path, pattern))) return false;
  return findRoute(routes, method, path, search) !== undefined;
}

/** The first route pattern a request matches, for usage records without identifiers. */
export function routePattern(routes: readonly RouteRule[], method: string, path: string, search?: URLSearchParams): string {
  return findRoute(routes, method, path, search)?.path ?? "?";
}
