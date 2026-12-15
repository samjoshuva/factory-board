import * as React from "react"
import { Loader2, Send } from "lucide-react"

import { Button } from "@/components/ui/button"
import { Kbd } from "@/components/ui/kbd"
import { cn } from "@/lib/utils"

export interface ComposerProps {
  id: string
  /** Names the box for screen readers; the placeholder is only an example. */
  label: string
  value: string
  onChange: (value: string) => void
  /** Called on the send button and on Cmd or Ctrl plus Enter. */
  onSend: () => void
  placeholder?: string
  /** The send button's words: the action, not "Submit". */
  sendLabel?: string
  /** Disables sending and shows progress on the button. */
  busy?: boolean
  /** Other reasons sending is not allowed (for example the agent is unavailable). */
  disabled?: boolean
  autoFocus?: boolean
  /** Rows when empty. The box grows with what is typed, up to about ten lines. */
  rows?: number
  /** What happens to the message, said once, at the left of the footer. */
  hint?: React.ReactNode
  /** Secondary actions, between the hint and the send button. */
  actions?: React.ReactNode
  className?: string
}

/**
 * One frame for every box that sends words to an agent: the text, then a footer with what happens to the words
 * and the send button inside the same border. Cmd or Ctrl plus Enter sends; the shortcut is shown on the button.
 */
export const Composer = React.forwardRef<HTMLTextAreaElement, ComposerProps>(
  ({ id, label, value, onChange, onSend, placeholder, sendLabel = "Send", busy, disabled, autoFocus, rows = 2, hint, actions, className }, ref) => {
    const canSend = value.trim() !== "" && !busy && !disabled
    return (
      <div
        className={cn(
          "flex flex-col rounded-lg border border-input bg-background shadow-sm transition-shadow focus-within:ring-2 focus-within:ring-ring focus-within:ring-offset-2 focus-within:ring-offset-background",
          className
        )}
      >
        <label htmlFor={id} className="sr-only">
          {label}
        </label>
        <textarea
          id={id}
          ref={ref}
          rows={rows}
          autoFocus={autoFocus}
          placeholder={placeholder}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
              e.preventDefault()
              if (canSend) onSend()
            }
          }}
          className="max-h-60 min-h-[3.25rem] w-full resize-none rounded-t-lg bg-transparent px-3 pb-1 pt-3 text-base [field-sizing:content] placeholder:text-muted-foreground focus-visible:outline-none md:text-sm"
        />
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1 px-2 pb-2 pt-1">
          {hint && <p className="min-w-0 flex-1 basis-40 px-1 text-xs text-muted-foreground">{hint}</p>}
          {!hint && <span className="flex-1" />}
          {actions}
          <Button type="button" size="sm" disabled={!canSend} onClick={onSend}>
            {busy ? <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden /> : <Send aria-hidden />}
            {sendLabel}
            <Kbd className="hidden border-primary-foreground/30 bg-transparent text-primary-foreground/80 sm:inline-flex" aria-hidden>
              ⌘↵
            </Kbd>
          </Button>
        </div>
      </div>
    )
  }
)
Composer.displayName = "Composer"
