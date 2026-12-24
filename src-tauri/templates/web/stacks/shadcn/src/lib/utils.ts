import { type ClassValue, clsx } from "clsx";
import { twMerge } from "tailwind-merge";

/** Joins classes. When two of them conflict, such as `px-2` and `px-4`, the last one wins. */
export function cn(...classes: ClassValue[]) {
  return twMerge(clsx(classes));
}
