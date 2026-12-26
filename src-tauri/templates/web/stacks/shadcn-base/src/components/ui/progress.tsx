import { Progress as ProgressPrimitive } from "@base-ui/react/progress";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export interface ProgressProps
  extends Omit<ComponentProps<typeof ProgressPrimitive.Root>, "className" | "value"> {
  className?: string;
  value?: number;
}

export function Progress({ className, value = 0, ...props }: ProgressProps) {
  const clamped = Math.min(100, Math.max(0, Number(value) || 0));
  return (
    <ProgressPrimitive.Root
      {...props}
      value={clamped}
      className={cn(
        "relative h-2 w-full overflow-hidden rounded-full bg-secondary",
        className,
      )}
    >
      <ProgressPrimitive.Track className="h-full">
        <ProgressPrimitive.Indicator className="bg-primary transition-[width]" />
      </ProgressPrimitive.Track>
    </ProgressPrimitive.Root>
  );
}
