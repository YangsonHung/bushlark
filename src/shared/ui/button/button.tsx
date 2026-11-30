import type { ComponentProps } from "react";

export function Button({
  variant = "secondary",
  className = "",
  type = "button",
  ref,
  ...props
}: ComponentProps<"button"> & { variant?: "primary" | "secondary" | "danger" | "quiet" }) {
  return (
    <button
      type={type}
      className={"button button--" + variant + " " + className}
      ref={ref}
      {...props}
    />
  );
}
