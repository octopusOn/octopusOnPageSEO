import type { MetadataRoute } from "next";

import { getSitemap } from "@/lib/cms";
import { site } from "@/lib/site";

export const revalidate = 3600;

const absolute = (url: string) => `${site.url}${url}`;

/** Every published, indexable page of the CMS in every language, with its language versions. */
export default async function sitemap(): Promise<MetadataRoute.Sitemap> {
  const ecoLangs = ["en", "tr", "de", "es"] as const;
  const ecoAlternates: Record<string, string> = {
    en: absolute("/en/ecosystem"),
    tr: absolute("/tr/ecosystem"),
    de: absolute("/de/ecosystem"),
    es: absolute("/es/ecosystem"),
    "x-default": absolute("/en/ecosystem"),
  };
  const ecosystemEntries: MetadataRoute.Sitemap = ecoLangs.map((code) => ({
    url: absolute(`/${code}/ecosystem`),
    changeFrequency: "weekly",
    priority: 0.9,
    alternates: { languages: ecoAlternates },
  }));

  try {
    const { default_locale: defaultLocale, urls } = await getSitemap();
    const cmsEntries: MetadataRoute.Sitemap = urls.map((entry) => {
      const languages: Record<string, string> = Object.fromEntries(Object.entries(entry.alternates).map(([code, url]) => [code, absolute(url)]));
      const fallback = entry.alternates[defaultLocale];
      if (fallback) languages["x-default"] = absolute(fallback);
      return {
        url: absolute(entry.url),
        lastModified: entry.updated_at ?? undefined,
        changeFrequency: entry.type === "post" || entry.type === "category" ? "weekly" : "monthly",
        priority: entry.type === "home" ? 1 : 0.7,
        alternates: { languages },
      };
    });
    return [...cmsEntries, ...ecosystemEntries];
  } catch {
    // The CMS is unreachable: still expose ecosystem showcase entries.
    return ecosystemEntries;
  }
}
