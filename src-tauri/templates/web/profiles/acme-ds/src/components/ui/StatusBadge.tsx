import type { ComponentProps } from "react";

export interface StatusBadgeProps extends ComponentProps<"span"> {
  tone?: "success" | "warning" | "neutral" | "danger";
  children: string;
}

const tones = {
  success: "bg-emerald-100 text-emerald-800",
  warning: "bg-amber-100 text-amber-900",
  neutral: "bg-slate-200 text-slate-800",
  danger: "bg-rose-100 text-rose-800",
};

export function StatusBadge({
  tone = "success",
  className = "",
  children,
  ...props
}: StatusBadgeProps) {
  return (
    <span
      {...props}
      className={`rounded-full px-2.5 py-0.5 text-xs font-medium ${tones[tone]} ${className}`}
    >
      {children}
    </span>
  );
}
