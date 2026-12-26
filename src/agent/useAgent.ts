import { useCallback, useEffect, useRef, useState } from "react";
import { api, isTauriRuntime } from "../lib/tauri";
import type { AcpHarnessConfig, AcpUiEvent, AgentMode, AgentTaskKind, ChatSummary, ChatThread } from "../types";
import { applyUpdate, buildHistoryContext, deriveChatTitle, NO_ANSWER, type Target, type Turn } from "./turn";
import { offline, sessionEvent } from "./session";
import type { TurnOutcome } from "../lib/designStart";
import type { VisualReference } from "./visualReview";

/** The backend refuses a request while the libraries of the project are being installed. */
const INSTALLING = "Aguarde a instalação das dependências";

type Permission = Extract<AcpUiEvent, { eventType: "permission_request" }>;
type Wire = Extract<AcpUiEvent, { eventType: "raw_wire_log" }>;

interface ActiveChatMeta {
  id: string;
  title: string;
  createdAt: string;
  taskKind: AgentTaskKind | null;
}

function upsertSummary(list: ChatSummary[], summary: ChatSummary): ChatSummary[] {
  const next = list.filter((item) => item.id !== summary.id);
  next.push(summary);
  next.sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
  return next;
}

export function useAgent(
  mode: AgentMode,
  projectScope: string,
  sessionScope: string,
  repoPath: string | null,
  notify: (message: string) => void,
  onConfigChange?: (config: AcpHarnessConfig) => void,
) {
  const [session, setSession] = useState(offline);
  const [turns, setTurns] = useState<Turn[]>([]);
  const [permissions, setPermissions] = useState<Permission[]>([]);
  const [logs, setLogs] = useState<Wire[]>([]);
  const [phase, setPhase] = useState<"idle" | "connecting" | "working" | "cancelling">("idle");
  const [thinking, setThinking] = useState(false);
  const [startedAt, setStartedAt] = useState<number | null>(null);
  const [history, setHistory] = useState<ChatSummary[]>([]);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [activeChatId, setActiveChatId] = useState<string | null>(null);
  const [activeChatTitle, setActiveChatTitle] = useState("");
  const [needsHistoryContext, setNeedsHistoryContext] = useState(false);

  const active = useRef<{ id: string; sent: boolean; cancelled: boolean } | null>(null);
  const sessionRevision = useRef(0);
  const turnsRef = useRef<Turn[]>([]);
  const activeMetaRef = useRef<ActiveChatMeta | null>(null);
  const needsHistoryContextRef = useRef(false);
  const sessionConnectedRef = useRef(false);
  const repoPathRef = useRef(repoPath);
  repoPathRef.current = repoPath;
  sessionConnectedRef.current = session.connected;

  const busy = phase !== "idle";

  const commitTurns = useCallback((updater: (prev: Turn[]) => Turn[]): Turn[] => {
    const next = updater(turnsRef.current);
    turnsRef.current = next;
    setTurns(next);
    return next;
  }, []);

  const setNeedsContext = useCallback((value: boolean) => {
    needsHistoryContextRef.current = value;
    setNeedsHistoryContext(value);
  }, []);

  const clearActiveChat = useCallback(() => {
    activeMetaRef.current = null;
    setActiveChatId(null);
    setActiveChatTitle("");
    commitTurns(() => []);
    setPermissions([]);
    setNeedsContext(false);
  }, [commitTurns, setNeedsContext]);

  const refreshHistory = useCallback(async () => {
    if (!isTauriRuntime() || !repoPathRef.current) {
      setHistory([]);
      return;
    }
    setHistoryLoading(true);
    try {
      const items = await api.listChatHistory(mode);
      setHistory(items);
    } catch (err) {
      notify(String(err));
    } finally {
      setHistoryLoading(false);
    }
  }, [mode, notify]);

  const persistTurns = useCallback(
    async (nextTurns: Turn[]) => {
      if (!isTauriRuntime() || !repoPathRef.current || !activeMetaRef.current || !nextTurns.length) {
        return;
      }
      const meta = activeMetaRef.current;
      const thread: ChatThread = {
        id: meta.id,
        mode,
        title: meta.title,
        createdAt: meta.createdAt,
        updatedAt: new Date().toISOString(),
        taskKind: mode === "code" ? meta.taskKind : null,
        turns: nextTurns,
      };
      try {
        const summary = await api.saveChatThread(thread);
        setHistory((prev) => upsertSummary(prev, summary));
      } catch (err) {
        notify(String(err));
      }
    },
    [mode, notify],
  );

  // Reset active thread and reload persisted history when switching project or repository.
  useEffect(() => {
    clearActiveChat();
    setLogs([]);
    if (!isTauriRuntime() || !repoPath) {
      setHistory([]);
      return;
    }
    let cancelled = false;
    setHistoryLoading(true);
    void api
      .listChatHistory(mode)
      .then((items) => {
        if (!cancelled) setHistory(items);
      })
      .catch((err) => {
        if (!cancelled) notify(String(err));
      })
      .finally(() => {
        if (!cancelled) setHistoryLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [projectScope, repoPath, mode, clearActiveChat, notify]);

  // Changing agent binary/args/mock clears transport logs without wiping the user's open chat.
  useEffect(() => {
    setLogs([]);
    setPermissions([]);
  }, [sessionScope]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    const subscription = api.listenAcpEvents(mode, (evt) => {
      if (disposed) return;
      switch (evt.eventType) {
        case "connected":
        case "session_changed":
        case "disconnected":
          sessionRevision.current++;
          setSession((current) => sessionEvent(current, evt));
          if (evt.eventType === "disconnected") setPermissions([]);
          break;
        case "permission_request":
          setPermissions((p) => [...p, evt]);
          break;
        case "error":
          notify(evt.message);
          break;
        case "raw_wire_log":
          setLogs((l) => [...l.slice(-119), evt]);
          break;
        case "session_update":
        case "file_written": {
          const id = active.current?.id;
          if (id) {
            if (evt.eventType === "session_update") {
              setThinking(evt.update_type === "agent_thought_chunk");
              if (evt.update_type === "agent_thought_chunk") break;
            }
            commitTurns((t) => t.map((turn) => (turn.id === id ? applyUpdate(turn, evt) : turn)));
          }
          break;
        }
      }
    });
    void subscription
      .then(async () => {
        const revision = sessionRevision.current;
        const info = await api.acpStatus(mode);
        if (!disposed && revision === sessionRevision.current) setSession(info);
      })
      .catch((e) => notify(String(e)));
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten());
    };
  }, [mode, notify, commitTurns]);

  async function respond(requestId: string, optionId: string | null) {
    try {
      await api.acpRespondPermission(mode, requestId, optionId);
      setPermissions((p) => p.filter((v) => v.request_id !== requestId));
    } catch (err) {
      notify(String(err));
    }
  }

  async function connect(approveMcps?: string[]) {
    // The event channel can deliver newer session updates before invoke resolves.
    const revision = sessionRevision.current;
    const info = await api.acpConnect(mode, approveMcps);
    if (revision === sessionRevision.current) setSession(info);
  }

  async function disconnectIfConnected() {
    if (!sessionConnectedRef.current) return;
    try {
      await api.acpDisconnect(mode);
      sessionRevision.current++;
      setSession(offline);
    } catch (err) {
      notify(String(err));
    }
  }

  async function changeConnection(approveMcps?: string[]) {
    if (busy) return;
    setPhase("connecting");
    try {
      if (session.connected) {
        await api.acpDisconnect(mode);
        sessionRevision.current++;
        setSession(offline);
      }
      if (!session.connected || approveMcps) await connect(approveMcps);
    } catch (err) {
      notify(String(err));
    } finally {
      setPhase("idle");
    }
  }

  async function startNewChat() {
    if (busy) return;
    await disconnectIfConnected();
    clearActiveChat();
  }

  async function selectChat(chatId: string): Promise<boolean> {
    if (busy) return false;
    if (activeMetaRef.current?.id === chatId) return true;
    try {
      const thread = await api.loadChatThread(mode, chatId);
      await disconnectIfConnected();
      activeMetaRef.current = {
        id: thread.id,
        title: thread.title,
        createdAt: thread.createdAt,
        taskKind: thread.taskKind ?? null,
      };
      setActiveChatId(thread.id);
      setActiveChatTitle(thread.title);
      commitTurns(() => thread.turns);
      setPermissions([]);
      setNeedsContext(thread.turns.length > 0);
      return true;
    } catch (err) {
      notify(String(err));
      return false;
    }
  }

  async function renameChat(chatId: string, title: string): Promise<boolean> {
    const trimmed = title.trim();
    if (!trimmed) return false;
    try {
      const summary = await api.renameChatThread(mode, chatId, trimmed);
      setHistory((prev) => prev.map((item) => (item.id === chatId ? summary : item)));
      if (activeMetaRef.current?.id === chatId) {
        activeMetaRef.current = { ...activeMetaRef.current, title: summary.title };
        setActiveChatTitle(summary.title);
      }
      return true;
    } catch (err) {
      notify(String(err));
      return false;
    }
  }

  async function deleteChat(chatId: string): Promise<boolean> {
    const isActive = activeMetaRef.current?.id === chatId;
    if (busy && isActive) return false;
    try {
      await api.deleteChatThread(mode, chatId);
      setHistory((prev) => prev.filter((item) => item.id !== chatId));
      if (isActive) {
        await disconnectIfConnected();
        clearActiveChat();
      }
      return true;
    } catch (err) {
      notify(String(err));
      return false;
    }
  }

  async function send(
    request: string,
    target: Target | null,
    mock: boolean,
    reference?: VisualReference,
    taskKind: AgentTaskKind = "general",
  ): Promise<TurnOutcome> {
    if (!request.trim() || active.current || busy) return { kind: "waiting" };
    const priorTurns = turnsRef.current;
    const historyContext =
      needsHistoryContextRef.current && priorTurns.length > 0
        ? buildHistoryContext(priorTurns)
        : null;

    if (!activeMetaRef.current) {
      const now = new Date().toISOString();
      const chatId = crypto.randomUUID?.() ?? `chat-${Date.now()}`;
      const title = deriveChatTitle(request);
      activeMetaRef.current = {
        id: chatId,
        title,
        createdAt: now,
        taskKind: mode === "code" && taskKind !== "general" ? taskKind : null,
      };
      setActiveChatId(chatId);
      setActiveChatTitle(title);
    }

    const id = crypto.randomUUID?.() ?? String(Date.now());
    const pending = { id, sent: false, cancelled: false };
    active.current = pending;
    setThinking(false);
    setStartedAt(Date.now());
    const initialTurns = commitTurns((t) => [
      ...t,
      {
        id, mode, request, target, mock, response: "", files: [], tools: [], plan: [], sentAt: Date.now(),
        ...(taskKind !== "general" ? { taskKind } : {}),
      },
    ]);
    void persistTurns(initialTurns);

    try {
      if (!sessionConnectedRef.current) {
        setPhase("connecting");
        await connect();
        if (pending.cancelled) return { kind: "cancelled" };
      }
      pending.sent = true;
      setPhase("working");
      const result = await api.acpSendPrompt(
        mode,
        request,
        target?.docId,
        target?.nodeId,
        reference,
        taskKind,
        historyContext,
      );
      setNeedsContext(false);
      const completedTurns = commitTurns((t) =>
        t.map((turn) => (turn.id === id ? { ...turn, result } : turn)),
      );
      await persistTurns(completedTurns);
      if (result.stopReason === "end_turn") return { kind: "done" };
      if (result.stopReason === "cancelled") return { kind: "cancelled" };
      if (result.stopReason === "empty_response") return { kind: "failed", message: NO_ANSWER };
      return { kind: "failed", message: `O agente parou antes de terminar: ${result.stopReason}.` };
    } catch (err) {
      if (pending.cancelled) return { kind: "cancelled" };
      const failedTurns = commitTurns((t) =>
        t.map((turn) => (turn.id === id ? { ...turn, error: String(err) } : turn)),
      );
      await persistTurns(failedTurns);
      if (String(err).includes(INSTALLING)) return { kind: "waiting" };
      return { kind: "failed", message: String(err) };
    } finally {
      active.current = null;
      setPermissions([]);
      setPhase("idle");
      setThinking(false);
      setStartedAt(null);
    }
  }

  async function setConfigOption(configId: string, value: string | boolean) {
    if (busy) return;
    const revision = sessionRevision.current;
    const update = await api.acpSetConfigOption(mode, configId, value);
    if (revision === sessionRevision.current) setSession(update.session);
    if (update.config) onConfigChange?.(update.config);
  }

  async function cancel() {
    const turn = active.current;
    if (!turn) return;
    setPhase("cancelling");
    // There is no turn to cancel on the provider until the prompt has been sent.
    if (!turn.sent) {
      turn.cancelled = true;
      const cancelledTurns = commitTurns((turns) => turns.map((item) =>
        item.id === turn.id ? { ...item, error: "Pedido cancelado antes do envio." } : item));
      await persistTurns(cancelledTurns);
      return;
    }
    try {
      await api.acpCancelTurn(mode);
      if (active.current === turn) setPermissions([]);
    } catch (err) {
      notify(String(err));
      if (active.current === turn) setPhase("working");
    }
  }

  return {
    mode,
    session,
    turns,
    permissions,
    logs,
    busy,
    phase,
    /** The agent is reasoning, with nothing to show yet. */
    thinking,
    startedAt,
    history,
    historyLoading,
    activeChatId,
    activeChatTitle,
    needsHistoryContext,
    respond,
    toggleConnection: () => changeConnection(),
    /** Reconnects with these MCP packages authorized for the new session. */
    connectWith: (packages: string[]) => changeConnection(packages),
    setConfigOption,
    send,
    cancel,
    refreshHistory,
    startNewChat,
    selectChat,
    renameChat,
    deleteChat,
  };
}

export type AgentController = ReturnType<typeof useAgent>;
