import { useEffect, useRef, useState } from "react";
import { api, isTauriRuntime } from "../lib/tauri";
import type { AcpUiEvent, AgentMode } from "../types";
import { applyUpdate, type Target, type Turn } from "./turn";
import { offline, sessionEvent } from "./session";
import type { VisualReference } from "./visualReview";

type Permission = Extract<AcpUiEvent, { eventType: "permission_request" }>;
type Wire = Extract<AcpUiEvent, { eventType: "raw_wire_log" }>;

export function useAgent(mode: AgentMode, scope: string, notify: (message: string) => void) {
  const [session, setSession] = useState(offline);
  const [turns, setTurns] = useState<Turn[]>([]);
  const [permissions, setPermissions] = useState<Permission[]>([]);
  const [logs, setLogs] = useState<Wire[]>([]);
  const [phase, setPhase] = useState<"idle" | "connecting" | "working" | "cancelling">("idle");
  const active = useRef<string | null>(null);
  const sessionRevision = useRef(0);
  const busy = phase !== "idle";

  useEffect(() => {
    setTurns([]);
    setLogs([]);
    setPermissions([]);
  }, [scope]);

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
          const id = active.current;
          if (id) setTurns((t) => t.map((turn) => (turn.id === id ? applyUpdate(turn, evt) : turn)));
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
  }, [mode, notify]);

  async function respond(requestId: string, optionId: string | null) {
    try {
      await api.acpRespondPermission(mode, requestId, optionId);
      setPermissions((p) => p.filter((v) => v.request_id !== requestId));
    } catch (err) {
      notify(String(err));
    }
  }

  async function connect() {
    // The event channel can deliver newer session updates before invoke resolves.
    const revision = sessionRevision.current;
    const info = await api.acpConnect(mode);
    if (revision === sessionRevision.current) setSession(info);
  }

  async function toggleConnection() {
    if (busy) return;
    setPhase("connecting");
    try {
      if (session.connected) {
        await api.acpDisconnect(mode);
        setSession(offline);
      } else await connect();
    } catch (err) {
      notify(String(err));
    } finally {
      setPhase("idle");
    }
  }

  async function send(request: string, target: Target | null, mock: boolean, reference?: VisualReference) {
    if (!request.trim() || active.current || busy) return;
    const id = crypto.randomUUID?.() ?? String(Date.now());
    active.current = id;
    setTurns((t) => [
      ...t,
      { id, mode, request, target, mock, response: "", files: [], tools: [], plan: [] },
    ]);
    try {
      if (!session.connected) {
        setPhase("connecting");
        await connect();
      }
      setPhase("working");
      const result = await api.acpSendPrompt(mode, request, target?.docId, target?.nodeId, reference);
      setTurns((t) => t.map((turn) => (turn.id === id ? { ...turn, result } : turn)));
    } catch (err) {
      setTurns((t) => t.map((turn) => (turn.id === id ? { ...turn, error: String(err) } : turn)));
    } finally {
      active.current = null;
      setPermissions([]);
      setPhase("idle");
    }
  }

  async function cancel() {
    setPhase("cancelling");
    try {
      await api.acpCancelTurn(mode);
      setPermissions([]);
    } catch (err) {
      notify(String(err));
      if (active.current) setPhase("working");
    }
  }

  return { mode, session, turns, permissions, logs, busy, phase, respond, toggleConnection, send, cancel };
}

export type AgentController = ReturnType<typeof useAgent>;
