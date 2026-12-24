import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, isTauriRuntime } from "../lib/tauri";
import {
  resolveSelectedTarget,
  type ConflictAction,
  type DevServerSnapshot,
  type DevServerTarget,
} from "./devServer";

const EMPTY_SNAPSHOT: DevServerSnapshot = {
  repoPath: null,
  status: "stopped",
  external: false,
  activeTargetId: null,
  url: null,
  port: null,
  error: null,
  candidates: [],
  plan: null,
  logs: [],
};

export interface DevServerController {
  snapshot: DevServerSnapshot;
  selectedTarget: DevServerTarget | null;
  selectTarget: (targetId: string) => void;
  pending: boolean;
  logsOpen: boolean;
  setLogsOpen: (open: boolean) => void;
  confirmTarget: DevServerTarget | null;
  confirmError: string;
  dismissConfirm: () => void;
  requestStart: (target?: DevServerTarget) => void;
  confirmAndStart: () => Promise<void>;
  resolveConflict: (id: string, action: ConflictAction) => Promise<void>;
  stop: () => Promise<void>;
  restart: () => Promise<void>;
  clearLogs: () => Promise<void>;
  refresh: () => Promise<DevServerSnapshot | null>;
}

export function useDevServer(
  repoPath: string | null,
  visible: boolean,
  revisionKey: string,
  notify: (message: string) => void,
): DevServerController {
  const [snapshot, setSnapshot] = useState<DevServerSnapshot>(EMPTY_SNAPSHOT);
  const [preferredTargetId, setPreferredTargetId] = useState<string | null>(null);
  const [pending, setPending] = useState(false);
  const [logsOpen, setLogsOpen] = useState(false);
  const [confirmTarget, setConfirmTarget] = useState<DevServerTarget | null>(null);
  const [confirmError, setConfirmError] = useState("");
  const prevError = useRef<string | null>(null);

  const refresh = useCallback(async (): Promise<DevServerSnapshot | null> => {
    if (!isTauriRuntime() || !repoPath) {
      setSnapshot(EMPTY_SNAPSHOT);
      return null;
    }
    try {
      const next = await api.devServerState(preferredTargetId);
      setSnapshot(next);
      return next;
    } catch {
      return null;
    }
  }, [repoPath, preferredTargetId]);

  useEffect(() => {
    setPreferredTargetId(null);
  }, [repoPath]);

  useEffect(() => {
    if (visible) void refresh();
  }, [refresh, visible, revisionKey]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    const subscription = api.listenDevServerUpdates((next) => {
      if (!disposed) setSnapshot(next);
    });
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten());
    };
  }, []);

  useEffect(() => {
    if (snapshot.error && snapshot.error !== prevError.current) {
      setLogsOpen(true);
    }
    prevError.current = snapshot.error;
  }, [snapshot.error]);

  useEffect(() => {
    if (snapshot.status === "available") setLogsOpen(true);
  }, [snapshot.status]);

  const selectedTarget = useMemo(
    () => resolveSelectedTarget(snapshot.plan, preferredTargetId, snapshot.activeTargetId),
    [snapshot.plan, preferredTargetId, snapshot.activeTargetId],
  );

  useEffect(() => {
    if (!visible || pending || !selectedTarget?.trusted || selectedTarget.framework !== "vite"
      || (snapshot.status !== "stopped" && snapshot.status !== "available")) return;
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [visible, pending, selectedTarget, snapshot.status, refresh]);

  const selectTarget = useCallback((targetId: string) => {
    setPreferredTargetId(targetId);
  }, []);

  const dismissConfirm = useCallback(() => {
    if (pending) return;
    setConfirmTarget(null);
    setConfirmError("");
  }, [pending]);

  const runStart = useCallback(
    async (target: DevServerTarget, trust: boolean) => {
      if (pending) return;
      setPending(true);
      setConfirmError("");
      try {
        const next = await api.startDevServer(target.id, target.revision, trust);
        setSnapshot(next);
        setConfirmTarget(null);
      } catch (err) {
        const message = String(err).replace(/^Invalid input:\s*/i, "");
        const updated = await refresh();
        const refreshedTarget =
          updated?.plan?.targets.find((item) => item.id === target.id) ?? null;
        if (!trust && refreshedTarget && !refreshedTarget.trusted) {
          setConfirmTarget(refreshedTarget);
          setConfirmError(message);
        } else if (trust && refreshedTarget) {
          setConfirmTarget(refreshedTarget);
          setConfirmError(message);
        } else {
          setConfirmTarget(null);
          notify(message);
        }
      } finally {
        setPending(false);
      }
    },
    [pending, refresh, notify],
  );

  const requestStart = useCallback(
    (target?: DevServerTarget) => {
      const chosen = target ?? selectedTarget;
      if (!chosen || pending || snapshot.external) return;
      if (snapshot.status === "available" && snapshot.activeTargetId === chosen.id) {
        setLogsOpen(true);
        return;
      }
      if (chosen.trusted) {
        void runStart(chosen, false);
      } else {
        setConfirmError("");
        setConfirmTarget(chosen);
      }
    },
    [selectedTarget, pending, runStart, snapshot.status, snapshot.activeTargetId, snapshot.external],
  );

  const confirmAndStart = useCallback(async () => {
    if (!confirmTarget) return;
    await runStart(confirmTarget, true);
  }, [confirmTarget, runStart]);

  const resolveConflict = useCallback(async (id: string, action: ConflictAction) => {
    if (pending || !snapshot.candidates.some((item) => item.id === id)) return;
    setPending(true);
    try {
      const next = await api.resolveDevServerConflict(id, action);
      setSnapshot(next);
      if (next.external) setLogsOpen(false);
    } catch (err) {
      const updated = await refresh();
      if (!updated?.error || updated.candidates.length) notify(String(err).replace(/^Invalid input:\s*/i, ""));
    } finally {
      setPending(false);
    }
  }, [pending, snapshot.candidates, refresh, notify]);

  const stop = useCallback(async () => {
    if (pending) return;
    setPending(true);
    try {
      const next = await api.stopDevServer();
      setSnapshot(next);
    } catch (err) {
      notify(String(err));
    } finally {
      setPending(false);
    }
  }, [pending, notify]);

  const restart = useCallback(async () => {
    if (pending) return;
    setPending(true);
    try {
      const next = await api.restartDevServer();
      setSnapshot(next);
    } catch (err) {
      const message = String(err).replace(/^Invalid input:\s*/i, "");
      const updated = await refresh();
      const targetId = updated?.activeTargetId ?? selectedTarget?.id ?? null;
      const refreshedTarget =
        updated?.plan?.targets.find((item) => item.id === targetId) ?? null;
      if (refreshedTarget && !refreshedTarget.trusted) {
        setConfirmError(message);
        setConfirmTarget(refreshedTarget);
      } else {
        notify(message);
      }
    } finally {
      setPending(false);
    }
  }, [pending, refresh, selectedTarget?.id, notify]);

  const clearLogs = useCallback(async () => {
    try {
      const next = await api.clearDevServerLogs();
      setSnapshot(next);
    } catch (err) {
      notify(String(err));
    }
  }, [notify]);

  return {
    snapshot,
    selectedTarget,
    selectTarget,
    pending,
    logsOpen,
    setLogsOpen,
    confirmTarget,
    confirmError,
    dismissConfirm,
    requestStart,
    confirmAndStart,
    resolveConflict,
    stop,
    restart,
    clearLogs,
    refresh,
  };
}
