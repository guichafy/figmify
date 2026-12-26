import { useReducer } from "react";
import { createThemeDraft, reduceThemeDraft } from "../lib/themeDraft";
import type { ShadcnThemeDraft } from "../lib/shadcnTheme";
import type { ThemeContext } from "../types";

export function useThemeDraft(source: ThemeContext) {
  const [state, dispatch] = useReducer(reduceThemeDraft, source, createThemeDraft);
  const setDraft = (update: ShadcnThemeDraft | ((value: ShadcnThemeDraft) => ShadcnThemeDraft)) => {
    const draft = typeof update === "function" ? update(state.draft) : update;
    dispatch({ type: "edit", draft });
  };
  const accent = (accentTheme: string) => {
    if (accentTheme === state.draft.accentTheme) return;
    const origin = state.selection.values;
    setDraft({
      ...state.draft, accentTheme,
      accentOverrides: accentTheme === origin.accentTheme ? origin.accentOverrides : undefined,
    });
  };
  return { state, dispatch, setDraft, accent, customized: Object.keys(state.edits).length > 0 };
}
