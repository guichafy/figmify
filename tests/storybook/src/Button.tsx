import type { ReactNode } from "react";

export interface ButtonProps {
  children: ReactNode;
  disabled?: boolean;
}

export function Button({ children, disabled }: ButtonProps) {
  return <button className="acme-button" type="button" disabled={disabled}>{children}</button>;
}
