import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, isTauriRuntime } from "../lib/tauri";
import {
  connectedVite,
  parseVitePreference,
  rememberedViteId,
  resolveSelectedTarget,
  vitePreferenceKey,
  type ConflictAction,
  type DevServerSnapshot,
  type DevServerTarget,
  type VitePreference,
} from "./devServer";

const EMPTY_SNAPSHOT: DevServerSnapshot = {
  repoPath: null,
  status: "stopped",
  external: false,
  activeTargetId: null,
  url: null,
  port: null,
  error: null,
  suggestInstall: false,
  candidates: [],
  plan: null,
  logs: [],
};

export interface DevServerController {
  snapshot: DevServerSnapshot;
  selectedTarget: DevServerTarget | null;
  remembered: VitePreference | null;
  rememberedId: string | null;
  setReconnect: (enabled: boolean) => void;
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
  projectPath: string,
  repoPath: string | null,
  visible: boolean,
  revisionKey: string,
  notify: (message: string) => void,
): DevServerController {
  const [snapshot, setSnapshot] = useState<DevServerSnapshot>(EMPTY_SNAPSHOT);
  const [pending, setPending] = useState(false);
  const [logsOpen, setLogsOpen] = useState(false);
  const [confirmTarget, setConfirmTarget] = useState<DevServerTarget | null>(null);
  const [confirmError, setConfirmError] = useState("");
  const prevError = useRef<string | null>(null);
  const refreshSeq = useRef(0);
  const connecting = useRef(false);

  // CodeWorkspace remounts for each project/repository pair. Restore the
  // workspace script before discovery, even if it isn't the recommended one.
  const storageKey = useMemo(() => repoPath && vitePreferenceKey(projectPath, repoPath), [projectPath, repoPath]);
  const [preference, setPreference] = useState<VitePreference | null>(() => {
    try {
      return storageKey ? parseVitePreference(localStorage.getItem(storageKey)) : null;
    } catch {
      return null;
    }
  });
  const [preferredTargetId, setPreferredTargetId] = useState(preference?.targetId ?? null);

  const savePreference = useCallback((value: VitePreference | null) => {
    setPreference(value);
    if (!storageKey) return;
    try {
      if (value) localStorage.setItem(storageKey, JSON.stringify(value));
      else localStorage.removeItem(storageKey);
    } catch {
      notify("Não foi possível salvar a preferência do Vite neste dispositivo.");
    }
  }, [storageKey, notify]);

  const refresh = useCallback(async (): Promise<DevServerSnapshot | null> => {
    if (!isTauriRuntime() || !repoPath) {
      setSnapshot(EMPTY_SNAPSHOT);
      return null;
    }
    const seq = ++refreshSeq.current;
    try {
      const next = await api.devServerState(preferredTargetId);
      if (seq !== refreshSeq.current || next.repoPath !== repoPath) return null;
      setSnapshot(next);
      return next;
    } catch {
      return null;
    }
  }, [repoPath, preferredTargetId]);

  useEffect(() => {
    if (visible) void refresh();
  }, [refresh, visible, revisionKey]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    const subscription = api.listenDevServerUpdates((next) => {
      if (disposed || (next.repoPath && next.repoPath !== repoPath)) return;
      refreshSeq.current++;
      setSnapshot(next);
    });
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten());
    };
  }, [repoPath]);

  useEffect(() => {
    if (snapshot.error && snapshot.error !== prevError.current) {
      setLogsOpen(true);
    }
    prevError.current = snapshot.error;
  }, [snapshot.error]);

  const selectedTarget = useMemo(
    () => resolveSelectedTarget(snapshot.plan, preferredTargetId, snapshot.activeTargetId),
    [snapshot.plan, preferredTargetId, snapshot.activeTargetId],
  );
  const remembered = selectedTarget?.trusted && selectedTarget.framework === "vite"
    && selectedTarget.id === preference?.targetId && (!preferredTargetId || preferredTargetId === selectedTarget.id)
    && snapshot.repoPath === repoPath ? preference : null;
  const rememberedId = remembered && rememberedViteId(snapshot, remembered);
  const reconnectId = remembered?.enabled ? rememberedId : null;
  const setReconnect = useCallback((enabled: boolean) => {
    if (remembered) savePreference({ ...remembered, enabled });
  }, [remembered, savePreference]);

  useEffect(() => {
    if (snapshot.status === "available" && !reconnectId) setLogsOpen(true);
  }, [snapshot.status, reconnectId]);

  useEffect(() => {
    if (!visible || pending || confirmTarget || !selectedTarget?.trusted || selectedTarget.framework !== "vite"
      || (snapshot.status !== "stopped" && snapshot.status !== "available")) return;
    let checking = false;
    const onFocus = async () => {
      if (checking || document.hidden || document.querySelector("dialog[open]")) return;
      checking = true;
      try {
        await refresh();
      } finally {
        checking = false;
      }
    };
    window.addEventListener("focus", onFocus);
    const timer = remembered?.enabled ? window.setInterval(onFocus, 5000) : undefined;
    return () => {
      window.removeEventListener("focus", onFocus);
      window.clearInterval(timer);
    };
  }, [visible, pending, confirmTarget, selectedTarget, snapshot.status, refresh, remembered]);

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
        if (next.status === "starting" || next.status === "running") setReconnect(false);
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
    [pending, refresh, notify, setReconnect],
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

  const resolveConflict = useCallback(async (id: string, action: ConflictAction, automatic = false) => {
    if (pending || connecting.current || !snapshot.candidates.some((item) => item.id === id)) return;
    connecting.current = true;
    refreshSeq.current++;
    setPending(true);
    try {
      const next = await api.resolveDevServerConflict(id, action);
      setSnapshot(next);
      if (next.external) {
        if (!automatic && next.repoPath === repoPath) savePreference(connectedVite(next));
        setLogsOpen(false);
        if (automatic) notify(`Vite reconectado na porta ${next.port}.`);
      } else if (action === "restart") {
        setReconnect(false);
      }
    } catch (err) {
      // A stale ticket may have disappeared between discovery and attachment.
      // Wait for the next polling cycle instead of retrying in a tight loop.
      if (automatic) return;
      const updated = await refresh();
      if (!updated?.error || updated.candidates.length) notify(String(err).replace(/^Invalid input:\s*/i, ""));
    } finally {
      connecting.current = false;
      setPending(false);
    }
  }, [pending, snapshot.candidates, refresh, notify, repoPath, savePreference, setReconnect]);

  const attempted = useRef<DevServerSnapshot | null>(null);
  useEffect(() => {
    if (!reconnectId || pending || !visible || confirmTarget || document.hidden
      || document.querySelector("dialog[open]") || attempted.current === snapshot) return;
    attempted.current = snapshot;
    void resolveConflict(reconnectId, "connect", true);
  }, [snapshot, reconnectId, pending, visible, confirmTarget, resolveConflict]);

  const stop = useCallback(async () => {
    if (pending) return;
    setPending(true);
    try {
      const next = await api.stopDevServer();
      setReconnect(false);
      setSnapshot(next);
    } catch (err) {
      notify(String(err));
    } finally {
      setPending(false);
    }
  }, [pending, notify, setReconnect]);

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
    remembered,
    rememberedId,
    setReconnect,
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
