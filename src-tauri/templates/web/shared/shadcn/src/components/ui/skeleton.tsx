import { cva } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export interface SkeletonProps extends ComponentProps<"div"> {
  variant?: "line" | "card" | "avatar";
}

const skeletonVariants = cva("animate-pulse bg-muted", {
  variants: {
    variant: {
      line: "h-4 w-full rounded-md",
      card: "h-24 w-full rounded-xl",
      avatar: "size-10 rounded-full",
    },
  },
});

export function Skeleton({
  variant = "line",
  className,
  ...props
}: SkeletonProps) {
  return (
    <div {...props} className={cn(skeletonVariants({ variant }), className)} />
  );
}
