import { cva } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "@/lib/utils";

export interface BadgeProps extends ComponentProps<"span"> {
  variant?: "tinted" | "solid" | "outline";
  children: string;
}

const badgeVariants = cva(
  "inline-flex w-fit shrink-0 items-center rounded-full border border-transparent px-2.5 py-0.5 text-xs font-medium whitespace-nowrap",
  {
    variants: {
      variant: {
        tinted: "bg-primary/25 text-foreground",
        solid: "bg-primary text-primary-foreground",
        outline: "border-input text-foreground",
      },
    },
  },
);

export function Badge({ variant = "tinted", className, ...props }: BadgeProps) {
  return <span {...props} className={cn(badgeVariants({ variant }), className)} />;
}
