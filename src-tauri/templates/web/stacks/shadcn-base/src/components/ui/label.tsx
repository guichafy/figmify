import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export interface LabelProps extends ComponentProps<"label"> {
  required?: boolean;
  children?: ReactNode;
}

export function Label({ required = false, className, children, ...props }: LabelProps) {
  return (
    <label
      {...props}
      className={cn(
        "flex items-center gap-1 text-sm leading-none font-medium text-foreground select-none peer-disabled:cursor-not-allowed peer-disabled:opacity-50",
        className,
      )}
    >
      {children}
      {required && <span className="text-destructive">*</span>}
    </label>
  );
}
