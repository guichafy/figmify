import { cva } from "class-variance-authority";
import { Avatar as AvatarPrimitive } from "radix-ui";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export interface AvatarProps extends ComponentProps<typeof AvatarPrimitive.Root> {
  size?: "sm" | "default" | "lg";
  children?: ReactNode;
}

const avatarVariants = cva(
  "relative flex shrink-0 overflow-hidden rounded-full border border-border bg-muted",
  {
    variants: {
      size: {
        sm: "size-8 text-xs",
        default: "size-10 text-sm",
        lg: "size-12 text-base",
      },
    },
  },
);

export function Avatar({ size = "default", className, ...props }: AvatarProps) {
  return (
    <AvatarPrimitive.Root
      {...props}
      className={cn(avatarVariants({ size }), className)}
    />
  );
}

export function AvatarImage({
  className,
  ...props
}: ComponentProps<typeof AvatarPrimitive.Image>) {
  return (
    <AvatarPrimitive.Image
      {...props}
      className={cn("aspect-square size-full object-cover", className)}
    />
  );
}

export function AvatarFallback({
  className,
  ...props
}: ComponentProps<typeof AvatarPrimitive.Fallback>) {
  return (
    <AvatarPrimitive.Fallback
      {...props}
      className={cn(
        "flex size-full items-center justify-center rounded-full bg-muted font-medium text-muted-foreground",
        className,
      )}
    />
  );
}
