// The assistant to chat with about the open project (ADR 0087): a side panel with the project's
// chats, the writer (the same as AI writing's), suggested first questions, the approval card for
// paid data and changes, and a stop button. It is drawn on the document body, like dialogs.

import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowUp, Check, CircleAlert, CircleSlash, Database, LoaderCircle, MessageSquarePlus, PlugZap, Sparkles, Square, Trash2, Wrench, X } from "lucide-react";
import { Button, Empty } from "@octopusseo/ui";
import { api } from "../../api/client";
import type { ChatEntry, ChatView, ProjectRow } from "../../api/types";
import { useI18n } from "../../i18n";
import { useShell } from "../../lib/context";
import { explain } from "../../lib/errors";
import { formatUsd } from "../../lib/format";
import { refreshSpending } from "../../lib/PaidFrame";
import { Markdown } from "../content/Markdown";
import { STARTERS, argumentLine, toolLabel, turnWriterName, writerName } from "./chat";

const WRITER_STORAGE = "platform.chat.writer";

function savedWriter(): string | null {
  try {
    return localStorage.getItem(WRITER_STORAGE);
  } catch {
    return null;
  }
}

/** The title bar's button that opens the panel. */
export function AssistantButton({ open, onToggle }: { open: boolean; onToggle: () => void }) {
  const { t } = useI18n();
  return (
    <button type="button" className="assistant-button" aria-expanded={open} aria-haspopup="dialog" title={t("chat.open")} onClick={onToggle}>
      <Sparkles size={15} aria-hidden="true" />
      <span>{t("chat.title")}</span>
    </button>
  );
}

function ToolLine({ entry }: { entry: Extract<ChatEntry, { kind: "tool" }> }) {
  const { t, locale } = useI18n();
  const Icon = entry.outcome === "failed" ? CircleAlert : entry.outcome === "declined" ? CircleSlash : entry.outcome === "bought" || entry.outcome === "kept" ? Database : Wrench;
  return (
    <div className={`chat-tool outcome-${entry.outcome}`}>
      <Icon size={13} aria-hidden="true" />
      <span>{toolLabel(entry.name, entry.title, t)}</span>
      <span className="faint">
        · {t(`chat.outcome_${entry.outcome}`)}
        {entry.usd !== undefined && entry.usd > 0 && ` · ${formatUsd(entry.usd, locale)}`}
      </span>
    </div>
  );
}

function ApprovalCard({ entry, open, busy, onAnswer }: { entry: Extract<ChatEntry, { kind: "approval" }>; open: boolean; busy: boolean; onAnswer: (approve: boolean) => void }) {
  const { t, locale } = useI18n();
  return (
    <div className={`chat-approval${open ? " open" : ""}`} role={open ? "group" : undefined} aria-label={t("chat.approveTitle")}>
      <strong>{t("chat.approveTitle")}</strong>
      <ul>
        {entry.calls.map((call) => (
          <li key={call.id}>
            <span className="chat-approval-name">{toolLabel(call.name, call.title, t)}</span>
            <span className="chat-approval-price">{call.usd > 0 ? formatUsd(call.usd, locale) : call.action ? t("chat.free") : formatUsd(0, locale)}</span>
            {argumentLine(call.arguments) && <span className="faint small chat-approval-args">{argumentLine(call.arguments)}</span>}
            <span className="faint small">{call.action ? t("chat.approveChange") : t("chat.approveData")}</span>
          </li>
        ))}
      </ul>
      {entry.usd > 0 && <p className="small">{t("chat.approveTotal", { usd: formatUsd(entry.usd, locale) })}</p>}
      {open ? (
        <div className="chat-approval-actions">
          <Button small primary busy={busy} onClick={() => onAnswer(true)}>
            <Check size={14} />
            {t("chat.approve")}
          </Button>
          <Button small className="ghost" disabled={busy} onClick={() => onAnswer(false)}>
            {t("chat.skip")}
          </Button>
        </div>
      ) : (
        entry.decision && <span className={`oc-badge ${entry.decision === "approved" ? "good" : ""}`}>{t(entry.decision === "approved" ? "chat.approved" : "chat.skipped")}</span>
      )}
    </div>
  );
}

function Messages({ chat, answering, onAnswer }: { chat: ChatView; answering: boolean; onAnswer: (approve: boolean) => void }) {
  const { t, locale } = useI18n();
  const { go } = useShell();
  const lastApproval = chat.messages.map((entry) => entry.kind).lastIndexOf("approval");
  return (
    <>
      {chat.messages.map((entry, index) => {
        switch (entry.kind) {
          case "user":
            return (
              <div key={index} className="chat-msg user">
                <p>{entry.text}</p>
              </div>
            );
          case "assistant":
            return (
              <div key={index} className="chat-msg assistant">
                <Markdown text={entry.text} />
              </div>
            );
          case "tool":
            return <ToolLine key={index} entry={entry} />;
          case "approval":
            return <ApprovalCard key={index} entry={entry} open={chat.waiting && index === lastApproval && !entry.decision} busy={answering} onAnswer={onAnswer} />;
          case "turn":
            return (
              <p key={index} className="chat-turn faint small">
                {turnWriterName(entry.writer)}
                {entry.model && ` · ${entry.model}`} · {t("chat.turnCost", { usd: formatUsd(entry.cost_usd, locale) })}
                {entry.data_usd > 0 && ` · ${t("chat.turnData", { usd: formatUsd(entry.data_usd, locale) })}`}
                {entry.stopped && ` · ${t(`chat.stopped_${entry.stopped}`)}`}
              </p>
            );
          case "error": {
            const explained = explain({ code: entry.code, message: entry.message }, t);
            return (
              <div key={index} className="chat-error" role="alert">
                <CircleAlert size={15} aria-hidden="true" />
                <span>{explained.message}</span>
                {explained.page && (
                  <Button small className="ghost" onClick={() => go({ page: explained.page! })}>
                    {t(explained.action ?? "common.goToSources")}
                  </Button>
                )}
              </div>
            );
          }
        }
        return null;
      })}
    </>
  );
}

export function AssistantPanel({ project, onClose }: { project: ProjectRow; onClose: () => void }) {
  const { t, lang } = useI18n();
  const { go, jobs, fail } = useShell();
  const queryClient = useQueryClient();
  const [chatId, setChatId] = useState<number | null>(null);
  const [engine, setEngine] = useState<string | null>(savedWriter);
  const [draft, setDraft] = useState("");
  const scroller = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);

  const setup = useQuery({ queryKey: ["chat", "setup", project.id], queryFn: () => api.chatSetup(project.id) });
  const chat = useQuery({
    queryKey: ["chat", "view", chatId],
    queryFn: () => api.chat(chatId!),
    enabled: chatId !== null,
    // Job events read it again as the turn goes; this is the fallback.
    refetchInterval: (query) => (query.state.data?.running ? 2000 : false),
  });
  const view = chatId !== null ? chat.data : undefined;
  const ready = (setup.data?.writers ?? []).filter((writer) => writer.ready);
  const writer = ready.find((one) => one.engine === engine) ?? ready[0];
  const running = view?.running ? jobs.find((job) => job.id === view.running) : undefined;

  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: ["chat"] });
  };
  const send = useMutation({
    mutationFn: (text: string) => api.sendChat({ project_id: project.id, chat_id: chatId ?? undefined, text, engine: writer?.engine, lang }),
    onSuccess: (started) => {
      setDraft("");
      setChatId(started.chat_id);
      refresh();
    },
    onError: (thrown) => fail(thrown),
  });
  const answer = useMutation({
    mutationFn: (approve: boolean) => api.answerChat(chatId!, approve),
    onSuccess: () => {
      refresh();
      refreshSpending(queryClient);
    },
    onError: (thrown) => fail(thrown),
  });
  const stop = useMutation({ mutationFn: (id: string) => api.cancelJob(id), onSettled: refresh });
  const remove = useMutation({
    mutationFn: (id: number) => api.deleteChat(id),
    onSuccess: () => {
      setChatId(null);
      refresh();
    },
    onError: (thrown) => fail(thrown),
  });

  // Escape closes the panel; the question box has the focus when it opens.
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    document.addEventListener("keydown", key);
    input.current?.focus();
    return () => document.removeEventListener("keydown", key);
  }, [onClose]);
  // The newest message stays in sight.
  const count = view?.messages.length ?? 0;
  useEffect(() => {
    scroller.current?.scrollTo({ top: scroller.current.scrollHeight });
  }, [count, chatId, view?.running]);

  const busy = send.isPending || answer.isPending || Boolean(view?.running);
  const blocked = busy || Boolean(view?.waiting);
  const ask = (text: string) => {
    const question = text.trim();
    if (!question || blocked || !writer) return;
    send.mutate(question);
  };
  const step = running?.step && running.step !== "thinking" ? t("chat.stepTool", { tool: toolLabel(running.step, running.step, t) }) : t("chat.thinking");

  return createPortal(
    <aside className="assistant-panel" role="dialog" aria-label={t("chat.title")}>
      <header className="assistant-head">
        <div className="assistant-title">
          <Sparkles size={16} aria-hidden="true" />
          <strong>{t("chat.title")}</strong>
          <span className="faint small">{project.name}</span>
        </div>
        <div className="assistant-tools">
          {(setup.data?.chats.length ?? 0) > 0 && (
            <select className="oc-select assistant-chats" aria-label={t("chat.chats")} value={chatId ?? ""} onChange={(event) => setChatId(event.target.value ? Number(event.target.value) : null)}>
              <option value="">{t("chat.newChat")}</option>
              {setup.data!.chats.map((row) => (
                <option key={row.id} value={row.id}>
                  {row.waiting ? "● " : ""}
                  {row.title}
                </option>
              ))}
            </select>
          )}
          <button type="button" className="assistant-icon" title={t("chat.newChat")} aria-label={t("chat.newChat")} onClick={() => setChatId(null)}>
            <MessageSquarePlus size={16} />
          </button>
          {chatId !== null && (
            <button
              type="button"
              className="assistant-icon"
              title={t("chat.delete")}
              aria-label={t("chat.delete")}
              disabled={busy || remove.isPending}
              onClick={() => {
                if (window.confirm(t("chat.deleteConfirm"))) remove.mutate(chatId);
              }}
            >
              <Trash2 size={15} />
            </button>
          )}
          <button type="button" className="assistant-icon" title={t("common.close")} aria-label={t("common.close")} onClick={onClose}>
            <X size={16} />
          </button>
        </div>
      </header>
      <div className="assistant-body" ref={scroller} aria-live="polite">
        {setup.data && ready.length === 0 ? (
          <Empty icon={<PlugZap size={24} />} title={t("chat.noWriterTitle")}>
            <p className="small">{t("chat.noWriterText")}</p>
            <Button small primary onClick={() => go({ page: "sources" })}>
              {t("common.goToSources")}
            </Button>
          </Empty>
        ) : view && view.messages.length > 0 ? (
          <Messages chat={view} answering={answer.isPending} onAnswer={(approve) => answer.mutate(approve)} />
        ) : (
          chatId === null && (
            <div className="assistant-welcome">
              <p>{t("chat.welcome", { project: project.name })}</p>
              <div className="assistant-starters">
                {STARTERS.map((key) => (
                  <button key={key} type="button" className="assistant-starter" disabled={blocked || !writer} onClick={() => ask(t(key))}>
                    {t(key)}
                  </button>
                ))}
              </div>
            </div>
          )
        )}
        {busy && !view?.waiting && (
          <div className="chat-thinking" role="status">
            <LoaderCircle size={14} className="oc-spin" aria-hidden="true" />
            <span>{step}</span>
            {view?.running && (
              <Button small className="ghost" busy={stop.isPending} onClick={() => stop.mutate(view.running!)}>
                <Square size={12} />
                {t("chat.stop")}
              </Button>
            )}
          </div>
        )}
      </div>
      {ready.length > 0 && (
        <footer className="assistant-foot">
          <form
            className="assistant-ask"
            onSubmit={(event) => {
              event.preventDefault();
              ask(draft);
            }}
          >
            <textarea
              ref={input}
              className="oc-input assistant-input"
              rows={2}
              value={draft}
              maxLength={8000}
              placeholder={view?.waiting ? t("chat.waitingPlaceholder") : t("chat.placeholder")}
              aria-label={t("chat.question")}
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
                  event.preventDefault();
                  ask(draft);
                }
              }}
            />
            <Button primary type="submit" className="assistant-send" disabled={blocked || !draft.trim()} aria-label={t("chat.send")} title={t("chat.send")}>
              <ArrowUp size={16} />
            </Button>
          </form>
          <div className="assistant-meta">
            {ready.length > 1 ? (
              <select
                className="oc-select"
                aria-label={t("chat.writer")}
                value={writer?.engine ?? ""}
                onChange={(event) => {
                  setEngine(event.target.value);
                  try {
                    localStorage.setItem(WRITER_STORAGE, event.target.value);
                  } catch {
                    // Not remembered without storage.
                  }
                }}
              >
                {ready.map((one) => (
                  <option key={one.engine} value={one.engine}>
                    {writerName(one)}
                    {one.model ? ` · ${one.model}` : ""}
                  </option>
                ))}
              </select>
            ) : (
              writer && (
                <span className="faint small">
                  {writerName(writer)}
                  {writer.model ? ` · ${writer.model}` : ""}
                </span>
              )
            )}
            <span className="faint small">{t("chat.costNote")}</span>
          </div>
        </footer>
      )}
    </aside>,
    document.body,
  );
}
