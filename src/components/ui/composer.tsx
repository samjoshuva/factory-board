import * as React from "react"
import { Loader2, Send } from "lucide-react"

import { Button, type ButtonProps } from "@/components/ui/button"
import { Kbd } from "@/components/ui/kbd"
import { withMod } from "@/lib/platform"
import { cn } from "@/lib/utils"

export interface ComposerProps {
  id: string
  /** Names the box. Screen readers only, unless `showLabel` is set. */
  label: string
  showLabel?: boolean
  value: string
  onChange: (value: string) => void
  /** Called on the send button and on Cmd or Ctrl plus Enter. */
  onSend: () => void
  placeholder?: string
  /** The send button's words: the action, not "Submit". */
  sendLabel?: string
  /** The send button's look. Use `destructive` only where the action stops or discards something. */
  sendVariant?: ButtonProps["variant"]
  /** Replaces the paper-plane icon; `null` shows none. */
  sendIcon?: React.ReactNode | null
  /** Disables sending and shows progress on the button. */
  busy?: boolean
  /** Other reasons sending is not allowed (for example the agent is unavailable). */
  disabled?: boolean
  /** Allow sending with nothing typed, where the note is optional. */
  allowEmpty?: boolean
  autoFocus?: boolean
  /** Rows when empty. The box grows with what is typed, up to about ten lines. */
  rows?: number
  /** What happens to the message, said once, at the left of the footer. */
  hint?: React.ReactNode
  /** Secondary actions, between the hint and the send button. */
  actions?: React.ReactNode
  /** Adds a ghost Cancel before the send button. */
  onCancel?: () => void
  /** One quiet line with no footer, for a box that opens when it is used. */
  collapsed?: boolean
  /** Sits at the right edge of a collapsed box, for example a shortcut key. */
  trailing?: React.ReactNode
  /** Stop presses in the footer taking focus from the box, so a box that closes on blur stays put. */
  keepFocus?: boolean
  onFocus?: React.FocusEventHandler<HTMLTextAreaElement>
  onEscape?: () => void
  className?: string
}

/**
 * One frame for every box that sends words to an agent: the text, then a footer with what happens to the words
 * and the send button inside the same border. Cmd or Ctrl plus Enter sends; the shortcut is shown on the button.
 */
export const Composer = React.forwardRef<HTMLTextAreaElement, ComposerProps>(
  (
    {
      id, label, showLabel, value, onChange, onSend, placeholder, sendLabel = "Send", sendVariant, sendIcon, busy, disabled, allowEmpty,
      autoFocus, rows = 2, hint, actions, onCancel, collapsed, trailing, keepFocus, onFocus, onEscape, className,
    },
    ref
  ) => {
    const canSend = (allowEmpty || value.trim() !== "") && !busy && !disabled
    const press = keepFocus ? (e: React.MouseEvent) => e.preventDefault() : undefined
    return (
      <div className={cn("flex flex-col gap-1.5", className)}>
        <label htmlFor={id} className={showLabel ? "text-sm font-medium" : "sr-only"}>
          {label}
        </label>
        <div className="relative flex flex-col rounded-lg border border-input bg-background shadow-sm transition-shadow focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background">
          <textarea
            id={id}
            ref={ref}
            rows={collapsed ? 1 : rows}
            autoFocus={autoFocus}
            placeholder={placeholder}
            value={value}
            onFocus={onFocus}
            onChange={(e) => onChange(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                e.preventDefault()
                if (canSend) onSend()
              } else if (e.key === "Escape" && onEscape) onEscape()
            }}
            className={cn(
              "max-h-60 w-full resize-none bg-transparent px-3 text-base [field-sizing:content] placeholder:text-muted-foreground focus-visible:outline-none md:text-sm",
              collapsed ? "min-h-9 overflow-hidden rounded-lg py-2 pr-10" : "min-h-[3.25rem] rounded-t-lg pb-1 pt-3"
            )}
          />
          {collapsed ? (
            trailing && <span className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2">{trailing}</span>
          ) : (
            <div className="flex flex-wrap items-center gap-x-2 gap-y-1 px-2 pb-2 pt-1" onMouseDown={press}>
              {hint ? <div className="min-w-0 flex-1 basis-40 px-1 text-xs text-muted-foreground">{hint}</div> : <span className="flex-1" />}
              {actions}
              {onCancel && (
                <Button type="button" size="sm" variant="ghost" disabled={busy} onClick={onCancel}>
                  Cancel
                </Button>
              )}
              <Button type="button" size="sm" variant={sendVariant} disabled={!canSend} onClick={onSend}>
                {busy ? <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden /> : sendIcon === undefined ? <Send aria-hidden /> : sendIcon}
                {sendLabel}
                <Kbd className="hidden border-current/30 bg-transparent text-current opacity-70 sm:inline-flex" aria-hidden>
                  {withMod("\u21b5")}
                </Kbd>
              </Button>
            </div>
          )}
        </div>
      </div>
    )
  }
)
Composer.displayName = "Composer"
