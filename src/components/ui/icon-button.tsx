import * as React from "react"

import { Button, type ButtonProps } from "@/components/ui/button"
import { Tooltip, TooltipContent, TooltipTrigger, useHasTooltipProvider } from "@/components/ui/tooltip"
import { cn } from "@/lib/utils"

export interface IconButtonProps extends Omit<ButtonProps, "aria-label" | "title" | "size" | "children"> {
  /** One plain verb ("Delete"). It is the accessible name and the Tooltip text. */
  label: string
  /** Full accessible name when a list of the same button needs telling apart ("Move #12 up"). */
  accessibleName?: string
  /** Keyboard shortcut shown beside the label in the Tooltip. */
  shortcut?: string
  tooltipSide?: React.ComponentProps<typeof TooltipContent>["side"]
  /** Compact square (h-7) for dense rows. */
  dense?: boolean
  children: React.ReactNode
}

/** The only way to make an icon-only button. The label feeds the name and the Tooltip. */
const IconButton = React.forwardRef<HTMLButtonElement, IconButtonProps>(
  ({ label, accessibleName, shortcut, tooltipSide, dense, variant = "ghost", className, children, ...props }, ref) => {
    const hasProvider = useHasTooltipProvider()
    const button = (
      <Button
        ref={ref}
        type="button"
        variant={variant}
        size="icon"
        aria-label={accessibleName ?? label}
        className={cn(dense && "h-7 w-7", className)}
        {...props}
      >
        {children}
      </Button>
    )
    if (!hasProvider) return button
    return (
      <Tooltip>
        <TooltipTrigger asChild>{button}</TooltipTrigger>
        <TooltipContent side={tooltipSide} className="[@media(hover:none)]:hidden">
          {label}
          {shortcut ? <kbd className="ml-2 font-mono text-xs text-muted-foreground">{shortcut}</kbd> : null}
        </TooltipContent>
      </Tooltip>
    )
  }
)
IconButton.displayName = "IconButton"

export { IconButton }
