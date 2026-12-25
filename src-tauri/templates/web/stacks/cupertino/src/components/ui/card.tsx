import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export interface CardProps extends ComponentProps<"div"> {
  label?: string;
  value?: string;
}

export function Card({ label, value, className, children, ...props }: CardProps) {
  return (
    <div
      {...props}
      className={cn(
        "flex flex-col gap-1.5 rounded-xl border bg-card/80 p-5 text-card-foreground shadow-lg backdrop-blur-xl",
        className,
      )}
    >
      {label && <p className="text-sm text-muted-foreground">{label}</p>}
      {value && <p className="text-2xl font-semibold">{value}</p>}
      {children}
    </div>
  );
}
