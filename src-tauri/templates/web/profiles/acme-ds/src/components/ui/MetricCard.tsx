import type { ComponentProps } from "react";

export interface MetricCardProps extends Omit<ComponentProps<"article">, "children"> {
  label: string;
  value: string;
  delta?: string;
}

export function MetricCard({ label, value, delta, className = "", ...props }: MetricCardProps) {
  return (
    <article
      {...props}
      className={`rounded-xl border border-slate-200 bg-white p-5 ${className}`}
    >
      <p className="text-sm text-slate-600">{label}</p>
      <p className="mt-2 text-2xl font-bold">{value}</p>
      {delta && <p className="mt-1 text-sm text-emerald-700">{delta}</p>}
    </article>
  );
}
