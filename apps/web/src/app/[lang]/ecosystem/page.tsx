import type { Metadata } from "next";
import Link from "next/link";

import { EcosystemExplorer, type EcosystemAppItem } from "@/components/EcosystemExplorer";
import aiCatalog from "@/lib/ai-models.catalog.json";
import ecosystemCatalog from "@/lib/ecosystem-catalog.json";
import { site } from "@/lib/site";

export const revalidate = 3600;

const SEO_APPS: EcosystemAppItem[] = [
  {
    id: "seo-crawler",
    repo: "seo-crawler",
    name: "OctopusOn SEO Crawler",
    category: "seo",
    palette: "deepEmerald",
    featured: true,
    aiCredits: true,
    tagline: {
      tr: "Screaming Frog alternatifi yüksek hızlı teknik SEO tarayıcısı — ücretsiz ve açık kaynak.",
      en: "High-speed technical SEO site crawler and Screaming Frog alternative — free & open source.",
    },
  },
  {
    id: "log-analyser",
    repo: "log-analyser",
    name: "OctopusOn Log Analyser",
    category: "seo",
    palette: "deepCobalt",
    featured: true,
    aiCredits: true,
    tagline: {
      tr: "Googlebot, Bingbot ve AI botlarının sunucu loglarını anlık doğrulayan log analiz aracı.",
      en: "Verify real search engine and AI crawler hits across millions of server log lines.",
    },
  },
  {
    id: "serp-checker",
    repo: "serp-checker",
    name: "OctopusOn SERP Checker",
    category: "seo",
    palette: "deepAmber",
    featured: true,
    aiCredits: true,
    tagline: {
      tr: "Masaüstünde konum bazlı SERP sıralama ve rakip görünürlük takibi.",
      en: "Localised SERP rank tracking and competitor visibility right from your desktop.",
    },
  },
  {
    id: "seo-keyword-research",
    repo: "seo-keyword-research",
    name: "OctopusOn Keyword Research",
    category: "seo",
    palette: "deepViolet",
    featured: true,
    aiCredits: true,
    tagline: {
      tr: "Arama hacmi, niyet kümeleri ve fırsat puanlarıyla anahtar kelime araştırma programı.",
      en: "Keyword volume, intent clustering, and opportunity scoring without bloated subscriptions.",
    },
  },
  {
    id: "index-checker",
    repo: "index-checker",
    name: "OctopusOn Index Checker",
    category: "seo",
    palette: "deepCyan",
    featured: true,
    aiCredits: true,
    tagline: {
      tr: "Binlerce URL'nin Google ve arama motoru dizin durumunu toplu kontrol edin.",
      en: "Bulk-verify indexation status across thousands of URLs in minutes.",
    },
  },
  {
    id: "geo-seo-platform",
    repo: "geo-seo-platform",
    name: "OctopusOn GEO-SEO Platform",
    category: "seo",
    palette: "deepIndigo",
    featured: true,
    aiCredits: true,
    href: "https://app.octopuson.com",
    tagline: {
      tr: "Web ve masaüstü ortak çalışma alanıyla AI görünürlüğü (GEO) + tam SEO platformu.",
      en: "Collaborative web & desktop workspace for AI search visibility (GEO) and technical SEO.",
    },
  },
];

const PAGE_COPY = {
  tr: {
    metaTitle: "OctopusOn Ekosistemi — 70+ Uygulama, OctoAgentBrowser, SEO Suite & Ortak Kredi",
    metaDesc:
      "6 ücretsiz SEO programı, OctoAgentBrowser otonom AI ajan tarayıcısı, 67+ native Mac uygulaması, merkezi AI model kataloğu ve tek my.octopuson.com ortak kredi cüzdanı.",
    eyebrow: "OctopusOn Ekosistemi · Tek Hesap · Sıfır Kilitlenme",
    h1: "SEO, AI Ajan Tarayıcı ve 70+ Native Uygulama Tek Ekosistemde",
    lead: "Tüm OctopusOn SEO yazılımlarımızı koruyup güçlendirirken; OctoAgentBrowser, OctoMind, 12 AI destekli Mac uygulaması ve onlarca hızlı masaüstü aracıyla tam bir üretkenlik ekosistemi sunuyoruz. Yerel modeller ve kendi API anahtarlarınız her zaman ücretsiz; tek cüzdanlı my.octopuson.com kredisi ise istediğiniz her programda anında çalışır.",
    ctaCredits: "my.octopuson.com Ortak Kredi",
    ctaSeo: "SEO Programlarına Git",
    ctaCatalog: "Canlı AI Model Kataloğu (JSON)",
    stats: [
      { label: "Toplam OctopusOn Uygulaması" },
      { label: "SEO Suite Programı (Ücretsiz)" },
      { label: "AI & Ortak Kredi Bağlı Uygulama" },
      { label: "Merkezi Katalogda AI Modeli" },
    ],
    pillarsTitle: "Ekosistemin 4 Ana Sütunu",
    pillarsLead: "İster yerel ve çevrimdışı çalışın, ister my.octopuson.com tek kredi cüzdanıyla tüm bulut modelleri tek tıkta kullanın.",
    pillars: [
      {
        badge: "Korunan & Açık Kaynak",
        title: "6 Profesyonel SEO Programı",
        desc: "Mevcut tüm SEO araçlarımız aynı adreslerde, sıfır kesintiyle ve açık kaynak olarak gelişmeye devam ediyor.",
        bullets: [
          "SEO Crawler, Log Analyser, SERP Checker, Keyword Research, Index Checker",
          "GEO-SEO Platform (app.octopuson.com) ekip çalışma alanı ve MCP desteği",
          "my.octopuson.com kredisiyle DataForSEO, Serper, Yandex ve AI şablonları",
        ],
      },
      {
        badge: "Yeni Amiral Gemisi",
        title: "OctoAgentBrowser — Otonom AI Ajan Tarayıcı",
        desc: "Hem insan hem AI ajanlar için tasarlanan çok profilli Chromium tarayıcı.",
        bullets: [
          "Yerleşik AI Agent Chat (⌘J) ile bilet araştırın, karşılaştırın, form doldurun",
          "Sıfır-sızıntılı Kişisel Form Kasası (Yolcu / Adres / Fatura — Keychain şifreli)",
          "Paralel çoklu sekme araştırma, sıralanabilir karşılaştırma tablosu ve -%96 token tasarrufu",
          "Doğal dille zamanlanmış fiyat/stok izleyicileri, PDF/ekran görüntüsü eki ve sesli komut",
        ],
      },
      {
        badge: "Tek Cüzdan · Tüm Uygulamalar",
        title: "my.octopuson.com Ortak Kredi Sistemi",
        desc: "Bir kez kredi yükleyin; SEO araçlarından OctoAgentBrowser'a, OctoMail'den OctoPDF'e tüm programlarda dilediğiniz gibi harcayın.",
        bullets: [
          "octopuson-auto Akıllı Maliyet Yönlendirici (%40–60 daha uzun kredi ömrü)",
          "Canlı SSE token akışı + Anthropic Prompt Cache indirimi",
          "Uygulama bazlı günlük/aylık harcama limitleri ve program içi canlı düşük bakiye uyarısı",
          "Tek tık PKCE bağlantıyla Mac'teki tüm OctopusOn uygulamaları otomatik bağlanır",
        ],
      },
      {
        badge: "Otomatik Senkron",
        title: "Merkezi AI Model Kataloğu (/api/v1/ai/models.json)",
        desc: "Yeni modeller çıktıkça tek JSON kaynaktan tüm OctopusOn uygulamalarına otomatik olarak güncellenir.",
        bullets: [
          "OpenAI, Anthropic Claude, Google Gemini, DeepSeek, xAI, Mistral, Groq, OpenRouter",
          "Ollama, LM Studio ve Apple MLX yerel modelleri için RAM uyumluluk bilgisi",
          "Bağlam penceresi, fiyatlandırma, görsel/araç çağrısı yetenekleri ve ETag 304 önbellekleme",
        ],
      },
    ],
    catalogTitle: "Tüm OctopusOn Uygulama Kataloğu",
    catalogLead: "SEO programları, AI destekli masaüstü uygulamalar ve Apple Silicon için geliştirilen tüm native araçları arayın veya kategoriye göre filtreleyin.",
    explorer: {
      searchLabel: "Ekosistemde uygulama ara",
      searchPlaceholder: "Uygulama, özellik veya kategori ara (örn. OctoAgentBrowser, SEO, PDF, Mail, VM, Ollama)…",
      showingCount: "{shown} / {total} uygulama gösteriliyor",
      aiBadge: "AI + OctoKredi",
      seoBadge: "SEO Suite",
      featuredBadge: "Öne Çıkan",
      openProgram: "Program Sayfası",
      empty: "Aramanıza uygun uygulama bulunamadı.",
      categories: [
        { id: "all", label: "Tümü" },
        { id: "seo", label: "SEO Suite (6)" },
        { id: "ai", label: "AI + Ortak Kredi (19)" },
        { id: "featured", label: "Öne Çıkanlar" },
        { id: "productivity", label: "Üretkenlik" },
        { id: "media-design", label: "Medya & Tasarım" },
        { id: "developer", label: "Geliştirici & DevOps" },
        { id: "network-privacy", label: "Ağ & Gizlilik" },
        { id: "system-hardware", label: "Sistem & Donanım" },
        { id: "game-dev", label: "Oyun & 3D" },
      ],
    },
  },
  en: {
    metaTitle: "OctopusOn Ecosystem — 70+ Native Apps, OctoAgentBrowser, SEO Suite & Unified Credits",
    metaDesc:
      "6 free open-source SEO programs, OctoAgentBrowser autonomous AI browser, 67+ native Mac apps, centralized AI Model Catalog JSON, and unified my.octopuson.com credits.",
    eyebrow: "OctopusOn Ecosystem · One Wallet · Zero Lock-In",
    h1: "SEO Suite, Autonomous AI Browser, and 70+ Native Apps in One Ecosystem",
    lead: "All 6 OctopusOn SEO programs remain 100% preserved, free, and open source — now powering a full native suite featuring OctoAgentBrowser, OctoMind, 12 AI-connected Mac apps, and 67+ Apple Silicon utilities. Local Ollama models and your own API keys stay free forever; one my.octopuson.com credit balance works everywhere.",
    ctaCredits: "my.octopuson.com Unified Credits",
    ctaSeo: "Browse SEO Programs",
    ctaCatalog: "Live AI Model Catalog (JSON)",
    stats: [
      { label: "Total OctopusOn Apps" },
      { label: "SEO Suite Programs (Free)" },
      { label: "AI & Unified Credits Apps" },
      { label: "Models in Central AI Catalog" },
    ],
    pillarsTitle: "Four Pillars of the OctopusOn Ecosystem",
    pillarsLead: "Run 100% offline with local models or top up once at my.octopuson.com to unlock cloud AI and SEO APIs across every app.",
    pillars: [
      {
        badge: "Preserved & Open Source",
        title: "6 Professional SEO Programs",
        desc: "Every existing SEO tool stays right where it is — fast, open source, and continuously upgraded.",
        bullets: [
          "SEO Crawler, Log Analyser, SERP Checker, Keyword Research, Index Checker",
          "GEO-SEO Platform (app.octopuson.com) team workspace & OAuth MCP server",
          "Pay-as-you-go DataForSEO, Serper, Yandex, and AI templates via shared credits",
        ],
      },
      {
        badge: "Flagship AI Browser",
        title: "OctoAgentBrowser — Autonomous AI Chromium",
        desc: "Multi-profile isolated Chromium built for both humans and autonomous AI agents.",
        bullets: [
          "In-browser AI Agent Chat (⌘J) to research flights, compare prices, and fill forms",
          "Zero-Leak Personal Form Profiles Vault (Passenger / Address / Billing, Keychain encrypted)",
          "Parallel multi-tab research with interactive sortable comparison tables & up to -96% token savings",
          "Natural-language scheduled price/stock watchers, PDF/screenshot attachments, and voice input",
        ],
      },
      {
        badge: "One Wallet · Every App",
        title: "my.octopuson.com Unified Credit System",
        desc: "Top up once and spend freely across SEO tools, OctoAgentBrowser, OctoMail, OctoPDF, OctoRead, OctoMind, and more.",
        bullets: [
          "octopuson-auto Smart Cost Router (extends credit life by 40–60%)",
          "Real-time SSE streaming + automatic Anthropic Prompt Cache discounts",
          "Per-app daily/monthly spending limits & live in-app low-balance warnings",
          "One-click PKCE sign-in connects every OctopusOn app on your Mac automatically",
        ],
      },
      {
        badge: "Auto-Synced JSON",
        title: "Centralized AI Model Catalog (/api/v1/ai/models.json)",
        desc: "Every OctopusOn app pulls newly released cloud and local AI models automatically from one canonical JSON feed.",
        bullets: [
          "OpenAI, Anthropic Claude, Google Gemini, DeepSeek, xAI, Mistral, Groq, OpenRouter",
          "Apple Silicon RAM fit guidance for Ollama, LM Studio, and Apple MLX local models",
          "Context windows, pricing, vision/tool-calling flags, and ETag 304 caching",
        ],
      },
    ],
    catalogTitle: "Complete OctopusOn Application Catalog",
    catalogLead: "Search and filter all 6 SEO programs, 13 AI-connected desktop apps, and 67+ native Apple Silicon utilities.",
    explorer: {
      searchLabel: "Search apps in the OctopusOn ecosystem",
      searchPlaceholder: "Search app, feature, or category (e.g. OctoAgentBrowser, SEO, PDF, Mail, VM, Ollama)…",
      showingCount: "Showing {shown} of {total} apps",
      aiBadge: "AI + OctoCredits",
      seoBadge: "SEO Suite",
      featuredBadge: "Featured",
      openProgram: "Program Page",
      empty: "No applications matched your filter.",
      categories: [
        { id: "all", label: "All" },
        { id: "seo", label: "SEO Suite (6)" },
        { id: "ai", label: "AI + Credits (19)" },
        { id: "featured", label: "Featured" },
        { id: "productivity", label: "Productivity" },
        { id: "media-design", label: "Media & Design" },
        { id: "developer", label: "Developer & DevOps" },
        { id: "network-privacy", label: "Network & Privacy" },
        { id: "system-hardware", label: "System & Hardware" },
        { id: "game-dev", label: "Game Dev & 3D" },
      ],
    },
  },
} as const;

function copyFor(lang: string) {
  return lang === "tr" ? PAGE_COPY.tr : PAGE_COPY.en;
}

export async function generateMetadata({ params }: { params: Promise<{ lang: string }> }): Promise<Metadata> {
  const { lang } = await params;
  const c = copyFor(lang);
  return {
    title: c.metaTitle,
    description: c.metaDesc,
    alternates: {
      canonical: `${site.url}/${lang}/ecosystem`,
      languages: {
        en: `${site.url}/en/ecosystem`,
        tr: `${site.url}/tr/ecosystem`,
        de: `${site.url}/de/ecosystem`,
        es: `${site.url}/es/ecosystem`,
        "x-default": `${site.url}/en/ecosystem`,
      },
    },
  };
}

export default async function EcosystemPage({ params }: { params: Promise<{ lang: string }> }) {
  const { lang } = await params;
  const c = copyFor(lang);
  const creditsHref = lang === "tr" ? "https://my.octopuson.com/tr" : `https://my.octopuson.com/${lang === "de" || lang === "es" ? lang : "en"}`;

  const seoAppsWithHref: EcosystemAppItem[] = SEO_APPS.map((app) => ({
    ...app,
    href: app.href ?? `/${lang}/${app.id}`,
  }));

  const macApps = ecosystemCatalog as EcosystemAppItem[];
  const allApps: EcosystemAppItem[] = [...seoAppsWithHref, ...macApps];
  const aiCount = allApps.filter((a) => a.aiCredits).length;

  const statNumbers = [`${allApps.length}`, "6", `${aiCount}`, `${aiCatalog.models.length}`];

  return (
    <>
      <section className="eco-hero">
        <div className="container">
          <span className="eco-eyebrow">{c.eyebrow}</span>
          <h1>{c.h1}</h1>
          <p className="eco-lead">{c.lead}</p>
          <div className="eco-actions">
            <a href={creditsHref} className="button button-primary" rel="noopener">
              {c.ctaCredits} ↗
            </a>
            <Link href={`/${lang}/seo-crawler`} className="button button-ghost">
              {c.ctaSeo} →
            </Link>
            <a href="/api/v1/ai/models.json" className="button button-ghost" rel="noopener">
              {c.ctaCatalog}
            </a>
          </div>

          <div className="eco-stats">
            {c.stats.map((st, idx) => (
              <div key={st.label} className="eco-stat">
                <strong>{statNumbers[idx]}</strong>
                <span>{st.label}</span>
              </div>
            ))}
          </div>
        </div>
      </section>

      <section className="eco-section">
        <div className="container">
          <div className="eco-section-head">
            <h2>{c.pillarsTitle}</h2>
            <p>{c.pillarsLead}</p>
          </div>
          <div className="eco-pillars">
            {c.pillars.map((pillar, idx) => (
              <article key={pillar.title} className="eco-pillar">
                <span className="eco-pillar-badge">{pillar.badge}</span>
                <h3>{pillar.title}</h3>
                <p>{pillar.desc}</p>
                <ul>
                  {pillar.bullets.map((b) => (
                    <li key={b}>{b}</li>
                  ))}
                </ul>
                <div className="eco-pillar-links">
                  {idx === 0 && (
                    <>
                      <Link className="eco-chip-link" href={`/${lang}/seo-crawler`}>
                        SEO Crawler →
                      </Link>
                      <Link className="eco-chip-link" href={`/${lang}/log-analyser`}>
                        Log Analyser →
                      </Link>
                      <a className="eco-chip-link" href="https://app.octopuson.com" rel="noopener">
                        GEO-SEO Platform ↗
                      </a>
                    </>
                  )}
                  {idx === 2 && (
                    <a className="eco-chip-link" href={creditsHref} rel="noopener">
                      my.octopuson.com ↗
                    </a>
                  )}
                  {idx === 3 && (
                    <a className="eco-chip-link" href="/api/v1/ai/models.json" rel="noopener">
                      /api/v1/ai/models.json ↗
                    </a>
                  )}
                </div>
              </article>
            ))}
          </div>
        </div>
      </section>

      <section className="eco-section">
        <div className="container">
          <div className="eco-section-head">
            <h2>{c.catalogTitle}</h2>
            <p>{c.catalogLead}</p>
          </div>
          <EcosystemExplorer apps={allApps} lang={lang} labels={c.explorer as unknown as Parameters<typeof EcosystemExplorer>[0]["labels"]} />
        </div>
      </section>
    </>
  );
}
