import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CheckCircle2, CircleAlert, FolderPlus, Hourglass, LifeBuoy, Lock } from "lucide-react";
import { Button, Empty } from "@octopusseo/ui";
import { api } from "./api/client";
import { watch, type Mode } from "./api/transport";
import type { Job } from "./api/types";
import { useI18n } from "./i18n";
import { ShellContext, type Shell } from "./lib/context";
import { explain } from "./lib/errors";
import { isRunning, mergeJob } from "./lib/jobs";
import { refreshSpending } from "./lib/PaidFrame";
import { ReportProblem } from "./lib/ReportProblem";
import { useRoute } from "./lib/route";
import { canSpend, currentRole, pageAllowed } from "./lib/workspace";
import { Dashboard } from "./modules/dashboard/Dashboard";
import { Backlinks } from "./modules/backlinks/Backlinks";
import { Gap } from "./modules/gap/Gap";
import { KeywordExplorer } from "./modules/keywords/KeywordExplorer";
import { Overview } from "./modules/overview/Overview";
import { RankTracker } from "./modules/rank/RankTracker";
import { SiteAudit } from "./modules/audit/SiteAudit";
import { AiVisibility } from "./modules/ai/AiVisibility";
import { SearchConsole } from "./modules/gsc/SearchConsole";
import { Reports } from "./modules/reports/Reports";
import { Snapshots } from "./modules/snapshots/Snapshots";
import { LocalSeo } from "./modules/local/LocalSeo";
import { Content } from "./modules/content/Content";
import { ProjectPage } from "./modules/project/ProjectPage";
import { AlertBell } from "./modules/alerts/AlertBell";
import { AssistantButton, AssistantPanel } from "./modules/assistant/Assistant";
import { moduleOf } from "./modules/registry";
import { GlobalSearch } from "./modules/shell/GlobalSearch";
import { Sidebar } from "./modules/shell/Sidebar";
import { Settings } from "./modules/settings/Settings";
import { SyncChoiceDialog } from "./modules/settings/SyncCard";
import { Sources } from "./modules/sources/Sources";

/** Wait after a job ends before alerts are read again (they are looked for once it settles). */
const ALERTS_AFTER_JOB = 6000;

export function App({ mode }: { mode: Mode }) {
  const { t } = useI18n();
  const queryClient = useQueryClient();
  const [route, go] = useRoute();
  const [toast, setToast] = useState<{ text: string; error: boolean; report?: string } | null>(null);
  const [reporting, setReporting] = useState<string | null>(null);
  const [assistant, setAssistant] = useState(false);
  const closeAssistant = useCallback(() => setAssistant(false), []);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const notify = useCallback((text: string, error = false) => {
    setToast({ text, error });
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setToast(null), 5000);
  }, []);
  const fail = useCallback(
    (thrown: unknown) => {
      const explained = explain(thrown, t);
      setToast({ text: explained.message, error: true, report: explained.support?.detail });
      clearTimeout(timer.current);
      // A failure support can act on stays long enough to report it.
      timer.current = setTimeout(() => setToast(null), explained.support ? 12_000 : 5000);
    },
    [t],
  );
  useEffect(() => () => clearTimeout(timer.current), []);

  // A new page starts at its top.
  const scroller = useRef<HTMLDivElement>(null);
  useEffect(() => {
    scroller.current?.scrollTo({ top: 0 });
  }, [route.page, route.project, route.params.domain, route.params.keyword, route.params.url]);

  const info = useQuery({ queryKey: ["info"], queryFn: api.info });
  const projects = useQuery({ queryKey: ["projects"], queryFn: api.projects });
  const jobs = useQuery({
    queryKey: ["jobs"],
    queryFn: async () => (await api.jobs()).reduce(mergeJob, queryClient.getQueryData<Job[]>(["jobs"]) ?? []),
    refetchInterval: (query) => (query.state.data?.some(isRunning) ? 3000 : 20_000),
  });
  useEffect(() => {
    let stop: (() => void) | undefined;
    let disposed = false;
    void watch((job) => {
      // A sync brought data from the other side: everything is read again.
      if (job.kind === "sync") {
        void queryClient.invalidateQueries();
        return;
      }
      // Answers of scheduled checks were read from the provider's queue.
      if (job.kind === "rank-queue") {
        void queryClient.invalidateQueries({ queryKey: ["rank"] });
        return;
      }
      // Grid points or reviews were read from the queue.
      if (job.kind === "local-queue") {
        void queryClient.invalidateQueries({ queryKey: ["local"] });
        return;
      }
      queryClient.setQueryData<Job[]>(["jobs"], (old) => mergeJob(old ?? [], job));
      // The assistant's turn shows as it goes.
      if (job.kind === "chat") void queryClient.invalidateQueries({ queryKey: ["chat"] });
      if (job.status === "running") return;
      // Any finished work can change what is worth doing next.
      void queryClient.invalidateQueries({ queryKey: ["opportunities"] });
      void queryClient.invalidateQueries({ queryKey: ["project-dashboard"] });
      // Alerts are looked for a moment after work ends.
      setTimeout(() => void queryClient.invalidateQueries({ queryKey: ["alerts"] }), ALERTS_AFTER_JOB);
      if (job.kind === "account-login") {
        void queryClient.invalidateQueries({ queryKey: ["account"] });
        void queryClient.invalidateQueries({ queryKey: ["providers"] });
      }
      if (job.kind === "rank-check") {
        void queryClient.invalidateQueries({ queryKey: ["rank"] });
        refreshSpending(queryClient);
      }
      if (job.kind === "local-grid") {
        void queryClient.invalidateQueries({ queryKey: ["local"] });
        refreshSpending(queryClient);
      }
      if (job.kind === "content-brief" || job.kind === "content-writing") {
        void queryClient.invalidateQueries({ queryKey: ["content"] });
        refreshSpending(queryClient);
      }
      if (job.kind === "site-audit" || job.kind === "web-vitals") {
        void queryClient.invalidateQueries({ queryKey: ["audit"] });
        refreshSpending(queryClient);
      }
      if (job.kind === "ai-visibility") {
        void queryClient.invalidateQueries({ queryKey: ["ai"] });
        refreshSpending(queryClient);
      }
      if (job.kind === "search-console" || job.kind === "google-login") {
        void queryClient.invalidateQueries({ queryKey: ["gsc"] });
      }
      if (job.kind === "snapshot") {
        void queryClient.invalidateQueries({ queryKey: ["snapshots"] });
        void queryClient.invalidateQueries({ queryKey: ["snapshot-progress"] });
        // What the snapshot bought is kept for the modules' pages too.
        void queryClient.invalidateQueries({ queryKey: ["overview"] });
        void queryClient.invalidateQueries({ queryKey: ["backlinks"] });
        refreshSpending(queryClient);
      }
      if (job.kind === "link-watch") {
        void queryClient.invalidateQueries({ queryKey: ["backlinks"] });
        refreshSpending(queryClient);
      }
      if (job.kind === "chat") {
        // The assistant may have bought data, remembered a note or tracked keywords.
        void queryClient.invalidateQueries({ queryKey: ["project-memory"] });
        void queryClient.invalidateQueries({ queryKey: ["rank"] });
        void queryClient.invalidateQueries({ queryKey: ["overview"] });
        refreshSpending(queryClient);
      }
      if (job.kind === "report-email") {
        void queryClient.invalidateQueries({ queryKey: ["reports"] });
        refreshSpending(queryClient);
      }
      if (job.status === "failed" && job.error) notify(explain(job.error, t).message, true);
    }).then((unlisten) => {
      if (disposed) unlisten();
      else stop = unlisten;
    });
    return () => {
      disposed = true;
      stop?.();
    };
    // Subscribed once; `t` only changes with the language.
  }, [queryClient, notify]);

  const project = useMemo(() => {
    const list = projects.data ?? [];
    return list.find((row) => row.id === route.project) ?? (route.project === null ? (list[0] ?? null) : null);
  }, [projects.data, route.project]);
  const entry = moduleOf(route.page);
  const jobList = jobs.data ?? [];
  const shell: Shell = { mode, notify, fail, report: setReporting, go, params: route.params, project, jobs: jobList };

  let content: React.ReactNode;
  if (!pageAllowed(route.page)) {
    // A page the person's role in this shared workspace does not show.
    content = (
      <div className="oc-card">
        <Empty icon={<Lock size={28} />} title={t("teams.pageClosedTitle")}>
          <p>{t("teams.pageClosedText")}</p>
          <Button primary onClick={() => go({ page: "dashboard" })}>
            {t("common.toDashboard")}
          </Button>
        </Empty>
      </div>
    );
  } else if (!entry.ready) {
    content = (
      <div className="oc-card">
        <Empty icon={<Hourglass size={28} />} title={t("common.soonTitle")}>
          <p>{t("common.soonText")}</p>
        </Empty>
      </div>
    );
  } else if (entry.project && !project) {
    content = projects.isLoading ? null : (
      <div className="oc-card">
        <Empty icon={<FolderPlus size={28} />} title={t("common.noProjectTitle")}>
          <p>{t("common.noProjectText")}</p>
          <Button primary onClick={() => go({ page: "dashboard" })}>
            {t("common.toDashboard")}
          </Button>
        </Empty>
      </div>
    );
  } else if (route.page === "project" && project) {
    content = <ProjectPage key={project.id} project={project} />;
  } else if (route.page === "overview" && project) {
    content = <Overview key={project.id} project={project} />;
  } else if (route.page === "keywords" && project) {
    content = <KeywordExplorer key={project.id} project={project} />;
  } else if (route.page === "backlinks" && project) {
    content = <Backlinks key={project.id} project={project} />;
  } else if (route.page === "gap" && project) {
    content = <Gap key={project.id} project={project} />;
  } else if (route.page === "content" && project) {
    content = <Content key={project.id} project={project} />;
  } else if (route.page === "rank" && project) {
    content = <RankTracker key={project.id} project={project} />;
  } else if (route.page === "local" && project) {
    content = <LocalSeo key={project.id} project={project} />;
  } else if (route.page === "audit" && project) {
    content = <SiteAudit key={project.id} project={project} />;
  } else if (route.page === "ai" && project) {
    content = <AiVisibility key={project.id} project={project} />;
  } else if (route.page === "gsc" && project) {
    content = <SearchConsole key={project.id} project={project} />;
  } else if (route.page === "snapshots" && project) {
    content = <Snapshots key={project.id} project={project} />;
  } else if (route.page === "reports" && project) {
    content = <Reports key={project.id} project={project} />;
  } else if (route.page === "sources") {
    content = <Sources jobs={jobList} />;
  } else if (route.page === "settings") {
    content = <Settings info={info.data} />;
  } else {
    content = <Dashboard />;
  }

  return (
    <ShellContext.Provider value={shell}>
      <a className="skip-link" href="#main">
        {t("common.skipToContent")}
      </a>
      <div className="oc-shell oc-ground platform-shell">
        <Sidebar
          page={route.page}
          project={project}
          jobs={jobList}
          web={mode === "web"}
          version={info.data?.version}
          onPage={(page) => go({ page, project: project?.id ?? null })}
          projects={projects.data ?? []}
          assistant={project && canSpend() ? <AssistantButton open={assistant} onToggle={() => setAssistant((open) => !open)} /> : undefined}
          onProject={(id) => go({ page: entry.project ? route.page : "dashboard", project: id, params: route.params.tab ? { tab: route.params.tab } : {} })}
        />
        <main className="oc-work" id="main">
          <div className="oc-titlebar top-titlebar" data-tauri-drag-region>
            <span>
              OctopusOn SEO <span className="faint">/</span> {t("common.product")}
              {project && entry.project && (
                <>
                  {" "}
                  <span className="faint">/</span> {project.name}
                </>
              )}
            </span>
            <div className="titlebar-tools">
              {project && canSpend() && <AssistantButton open={assistant} onToggle={() => setAssistant((open) => !open)} />}
              {currentRole() !== "client" && <GlobalSearch />}
              {currentRole() !== "client" && <AlertBell />}
            </div>
          </div>
          <div className="page-scroll" ref={scroller}>
            <header className="oc-pagehead">
              <div className="oc-pagehead-text">
                <div className="row">
                  <span className="type-label">GEO-SEO PLATFORM</span>
                  {mode === "demo" && <span className="oc-badge accent">{t("common.demo")}</span>}
                  {!entry.ready && <span className="oc-badge">{t("common.soon")}</span>}
                </div>
                <h1 className="oc-pagehead-title">{t(entry.label)}</h1>
                <p className="oc-pagehead-lead">{t(entry.lead)}</p>
              </div>
            </header>
            {content}
          </div>
        </main>
        {toast && (
          <div className="oc-toasts" role="status" aria-live="polite">
            <div className={`oc-toast ${toast.error ? "error" : "success"}`}>
              {toast.error ? <CircleAlert size={17} /> : <CheckCircle2 size={17} />}
              <span>{toast.text}</span>
              {toast.report !== undefined && (
                <Button
                  small
                  onClick={() => {
                    setReporting(toast.report ?? "");
                    setToast(null);
                  }}
                >
                  <LifeBuoy size={14} />
                  {t("common.reportProblem")}
                </Button>
              )}
            </div>
          </div>
        )}
        {reporting !== null && (
          <ReportProblem
            detail={reporting}
            page={route.page}
            onClose={() => setReporting(null)}
            onSent={() => notify(t("common.reportSent"))}
            onFailed={(message) => notify(message, true)}
          />
        )}
        {assistant && project && canSpend() && <AssistantPanel key={project.id} project={project} onClose={closeAssistant} />}
        {mode === "desktop" && <SyncChoiceDialog />}
      </div>
    </ShellContext.Provider>
  );
}
