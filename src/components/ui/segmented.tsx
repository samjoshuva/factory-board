import * as React from "react"

import { cn } from "@/lib/utils"
import { Tooltip, TooltipContent, TooltipTrigger, useHasTooltipProvider } from "@/components/ui/tooltip"

export interface SegmentOption<T extends string> {
  value: T
  label: string
  icon?: React.ReactNode
  /** Hide the text and show only the icon (the label stays the accessible name and Tooltip). */
  iconOnly?: boolean
}

/** Segmented control: `rounded-md bg-muted p-0.5` with small buttons, radiogroup semantics, one radio selected at a time with arrow keys. */
function SegmentedControl<T extends string>({
  value,
  onChange,
  options,
  label,
  className,
}: {
  value: T
  onChange: (value: T) => void
  options: SegmentOption<T>[]
  label: string
  className?: string
}) {
  const hasProvider = useHasTooltipProvider()
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className={cn("inline-flex gap-0.5 rounded-md bg-muted p-0.5", className)}
      onKeyDown={(e) => {
        const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0
        if (!step && e.key !== "Home" && e.key !== "End") return
        e.preventDefault()
        const list = e.currentTarget
        const at = options.findIndex((o) => o.value === value)
        const next = options[e.key === "Home" ? 0 : e.key === "End" ? options.length - 1 : (at + step + options.length) % options.length]
        onChange(next.value)
        requestAnimationFrame(() => list.querySelector<HTMLElement>('[aria-checked="true"]')?.focus())
      }}
    >
      {options.map((o) => {
        const button = (
          <button
            type="button"
            role="radio"
            aria-checked={value === o.value}
            tabIndex={value === o.value ? 0 : -1}
            aria-label={o.iconOnly ? o.label : undefined}
            onClick={() => onChange(o.value)}
            className={cn(
              "inline-flex h-7 items-center gap-1.5 rounded-sm px-2.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
              value === o.value && "bg-card text-foreground shadow-card"
            )}
          >
            {o.icon}
            {o.iconOnly ? null : o.label}
          </button>
        )
        if (!o.iconOnly || !hasProvider) return <React.Fragment key={o.value}>{button}</React.Fragment>
        return (
          <Tooltip key={o.value}>
            <TooltipTrigger asChild>{button}</TooltipTrigger>
            <TooltipContent>{o.label}</TooltipContent>
          </Tooltip>
        )
      })}
    </div>
  )
}

export { SegmentedControl }
