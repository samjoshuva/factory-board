import * as React from "react"
import * as TooltipPrimitive from "@radix-ui/react-tooltip"

import { cn } from "@/lib/utils"

const ProviderPresent = React.createContext(false)

/** The one provider, mounted once in the app shell. Never mount another or pass a delay. */
function AppTooltipProvider({ children }: { children: React.ReactNode }) {
  return (
    <ProviderPresent.Provider value>
      <TooltipPrimitive.Provider delayDuration={400} skipDelayDuration={300}>
        {children}
      </TooltipPrimitive.Provider>
    </ProviderPresent.Provider>
  )
}

function useHasTooltipProvider() {
  return React.useContext(ProviderPresent)
}

const Tooltip = TooltipPrimitive.Root
const TooltipTrigger = TooltipPrimitive.Trigger

const TooltipContent = React.forwardRef<
  React.ElementRef<typeof TooltipPrimitive.Content>,
  React.ComponentPropsWithoutRef<typeof TooltipPrimitive.Content>
>(({ className, sideOffset = 6, ...props }, ref) => (
  <TooltipPrimitive.Portal>
    <TooltipPrimitive.Content
      ref={ref}
      sideOffset={sideOffset}
      className={cn(
        "z-[70] overflow-hidden rounded-md border border-border bg-popover px-2 py-1 text-xs text-popover-foreground shadow-card animate-in fade-in-0 motion-reduce:animate-none data-[state=closed]:animate-out data-[state=closed]:fade-out-0",
        className
      )}
      {...props}
    />
  </TooltipPrimitive.Portal>
))
TooltipContent.displayName = TooltipPrimitive.Content.displayName

export { Tooltip, TooltipTrigger, TooltipContent, AppTooltipProvider, useHasTooltipProvider }
