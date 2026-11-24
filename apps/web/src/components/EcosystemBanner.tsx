import Link from "next/link";

import aiCatalog from "@/lib/ai-models.catalog.json";
import ecosystemApps from "@/lib/ecosystem-catalog.json";

const COPY = {
  tr: {
    eyebrow: "OctopusOn Ekosistemi · Tek Cüzdan · Merkezi AI Kataloğu",
    title: "SEO araçlarının ötesinde: 70+ yerli uygulama, OctoAgentBrowser ve ortak kredi sistemi",
    lead: "Mevcut 6 profesyonel SEO programımız her zamanki gibi ücretsiz ve açık kaynak olarak korunurken; artık OctoAgentBrowser, OctoMind ve 12 AI destekli Mac uygulaması dahil tüm OctopusOn ekosistemi tek my.octopuson.com kredi cüzdanında birleşiyor.",
    ctaEcosystem: "Tüm Ekosistemi Keşfet",
    ctaCredits: "my.octopuson.com Kredi Paneli",
    highlights: [
      { title: "6 SEO Programı", desc: "SEO Crawler, Log Analyser, SERP, Keyword, Index ve GEO-SEO Platform" },
      { title: "OctoAgentBrowser", desc: "AI Agent Chat, -%96 token tasarrufu, sıfır-sızıntılı form kasası" },
      { title: `${ecosystemApps.length}+ Mac Uygulaması`, desc: "Apple Silicon için hızlı, çevrimdışı ve gizlilik odaklı yerel araçlar" },
      { title: `${aiCatalog.models.length} Güncel AI Modeli`, desc: "octopuson-auto yönlendirici + tek JSON katalog + yerel Ollama ücretsiz" },
    ],
  },
  en: {
    eyebrow: "OctopusOn Ecosystem · Unified Wallet · Central AI Catalog",
    title: "Beyond SEO tools: 70+ native apps, OctoAgentBrowser, and one unified credit wallet",
    lead: "All 6 OctopusOn SEO programs remain completely preserved, free, and open source — now joined by OctoAgentBrowser, OctoMind, 12 AI-connected Mac apps, and 67+ native desktop utilities sharing one my.octopuson.com credit wallet.",
    ctaEcosystem: "Explore the Ecosystem",
    ctaCredits: "my.octopuson.com Credits",
    highlights: [
      { title: "6 SEO Programs", desc: "SEO Crawler, Log Analyser, SERP, Keyword Research, Index, GEO-SEO" },
      { title: "OctoAgentBrowser", desc: "Built-in AI Agent Chat, up to -96% tokens, zero-leak form vault" },
      { title: `${ecosystemApps.length}+ Native Mac Apps`, desc: "Fast, privacy-first Apple Silicon apps with zero forced telemetry" },
      { title: `${aiCatalog.models.length} Live AI Models`, desc: "octopuson-auto smart router + central JSON catalog + free local Ollama" },
    ],
  },
  de: {
    eyebrow: "OctopusOn Ökosystem · Gemeinsames Guthaben · KI-Katalog",
    title: "Mehr als SEO-Tools: 70+ native Apps, OctoAgentBrowser und ein gemeinsames Credit-Konto",
    lead: "Alle 6 OctopusOn SEO-Programme bleiben kostenlos und Open Source — ergänzt durch OctoAgentBrowser, OctoMind, 12 KI-Apps und 67+ native Mac-Tools mit einem einzigen my.octopuson.com-Guthaben.",
    ctaEcosystem: "Ökosystem entdecken",
    ctaCredits: "my.octopuson.com Credits",
    highlights: [
      { title: "6 SEO-Programme", desc: "SEO Crawler, Log Analyser, SERP, Keywords, Index & GEO-SEO" },
      { title: "OctoAgentBrowser", desc: "Integrierter KI-Agent-Chat, bis zu -96 % Tokens, sicherer Formular-Tresor" },
      { title: `${ecosystemApps.length}+ Native Mac-Apps`, desc: "Schnell, lokal und datenschutzfreundlich für Apple Silicon" },
      { title: `${aiCatalog.models.length} Aktuelle KI-Modelle`, desc: "octopuson-auto Router + zentraler JSON-Katalog + lokales Ollama gratis" },
    ],
  },
  es: {
    eyebrow: "Ecosistema OctopusOn · Saldo Unificado · Catálogo IA Central",
    title: "Más allá del SEO: 70+ apps nativas, OctoAgentBrowser y una sola cartera de créditos",
    lead: "Los 6 programas SEO de OctopusOn siguen siendo gratuitos y de código abierto — ahora unidos a OctoAgentBrowser, OctoMind, 12 apps con IA y 67+ utilidades nativas para Mac bajo el mismo saldo de my.octopuson.com.",
    ctaEcosystem: "Explorar el Ecosistema",
    ctaCredits: "Créditos en my.octopuson.com",
    highlights: [
      { title: "6 Programas SEO", desc: "SEO Crawler, Log Analyser, SERP, Keywords, Index y GEO-SEO" },
      { title: "OctoAgentBrowser", desc: "Chat de Agente IA, hasta -96 % de tokens y bóveda de formularios" },
      { title: `${ecosystemApps.length}+ Apps Nativas Mac`, desc: "Rápidas, privadas y sin telemetría obligatoria para Apple Silicon" },
      { title: `${aiCatalog.models.length} Modelos IA`, desc: "Enrutador octopuson-auto + catálogo JSON central + Ollama local gratis" },
    ],
  },
} as const;

export function EcosystemBanner({ lang }: { lang: string }) {
  const copy = COPY[(lang in COPY ? lang : "en") as keyof typeof COPY];
  const creditsHref = lang === "tr" ? "https://my.octopuson.com/tr" : `https://my.octopuson.com/${lang === "de" || lang === "es" ? lang : "en"}`;

  return (
    <section className="eco-home-banner" aria-labelledby="eco-home-title">
      <div className="container">
        <div className="eco-home-card">
          <div>
            <span className="eco-eyebrow">{copy.eyebrow}</span>
            <h2 id="eco-home-title" style={{ margin: "0 0 0.75rem", fontSize: "clamp(1.35rem, 2.5vw, 1.9rem)" }}>
              {copy.title}
            </h2>
            <p className="eco-lead" style={{ marginBottom: "1.25rem", fontSize: "0.98rem" }}>
              {copy.lead}
            </p>
            <div className="eco-actions">
              <Link href={`/${lang}/ecosystem`} className="button button-primary">
                {copy.ctaEcosystem} →
              </Link>
              <a href={creditsHref} className="button button-ghost" rel="noopener">
                {copy.ctaCredits} ↗
              </a>
            </div>
          </div>

          <div className="eco-home-highlights">
            {copy.highlights.map((item) => (
              <div key={item.title} className="eco-home-mini">
                <strong>{item.title}</strong>
                <span>{item.desc}</span>
              </div>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
