import { useLayoutEffect, useState } from "react";
import { setTheme as setAppTheme } from "@tauri-apps/api/app";
import { Moon, Sun } from "lucide-react";
import { isTauriRuntime } from "../lib/tauri";

const options = [
  ["light", "Ativar modo claro", Sun],
  ["dark", "Ativar modo escuro", Moon],
] as const;

export function ThemeSwitch() {
  const [theme, setTheme] = useState<"light" | "dark">(
    document.documentElement.dataset.theme === "dark" ? "dark" : "light",
  );

  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.querySelector('meta[name="color-scheme"]')?.setAttribute("content", theme);
    if (isTauriRuntime()) {
      void setAppTheme(theme).catch((error) => console.warn("Tema da janela indisponível", error));
    }
  }, [theme]);

  return (
    <div role="group" aria-label="Aparência do Camadigo" className="flex rounded-full bg-surface p-[3px]">
      {options.map(([value, label, Icon]) => (
        <button
          key={value}
          type="button"
          title={label}
          aria-label={label}
          aria-pressed={theme === value}
          className="grid size-7 place-items-center rounded-full text-muted hover:text-ink aria-pressed:bg-panel aria-pressed:text-accent aria-pressed:shadow-control"
          onClick={() => {
            setTheme(value);
            try {
              localStorage.setItem("figforge.theme", value);
            } catch {
              // Keep the current session usable without persistent storage.
            }
          }}
        >
          <Icon size={16} strokeWidth={1.8} aria-hidden="true" />
        </button>
      ))}
    </div>
  );
}
