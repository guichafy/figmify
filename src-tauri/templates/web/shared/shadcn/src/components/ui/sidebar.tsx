import type { ComponentProps, ReactNode } from "react";
import { cn } from "@/lib/utils";

export interface SidebarProps extends ComponentProps<"aside"> {
  children?: ReactNode;
}

export function Sidebar({ className, ...props }: SidebarProps) {
  return (
    <aside
      {...props}
      className={cn(
        "flex w-64 shrink-0 flex-col gap-2 border-r border-sidebar-border bg-sidebar p-4 text-sidebar-foreground",
        className,
      )}
    />
  );
}

export interface SidebarNavItemProps extends ComponentProps<"button"> {
  active?: boolean;
  children?: ReactNode;
}

export function SidebarNavItem({
  active = false,
  type = "button",
  className,
  ...props
}: SidebarNavItemProps) {
  return (
    <button
      type={type}
      data-active={active}
      {...props}
      className={cn(
        "flex w-full items-center gap-2 rounded-md px-3 py-2 text-left text-sm font-medium transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring",
        active
          ? "bg-sidebar-accent text-sidebar-accent-foreground"
          : "bg-sidebar text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground",
        className,
      )}
    />
  );
}
