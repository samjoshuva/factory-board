import { useState, type ReactNode } from "react";
import { ChevronRight } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

/** Something most people never need, one press away. Closed, its content is not mounted. */
export function Fold({ label, open: first = false, onOpen, children }: { label: string; open?: boolean; onOpen?: (open: boolean) => void; children: ReactNode }) {
  const [open, setOpen] = useState(first);
  return (
    <div className="flex flex-col gap-3">
      <Button
        type="button"
        variant="ghost"
        size="sm"
        aria-expanded={open}
        className="-ml-2 w-fit px-2 text-muted-foreground"
        onClick={() => {
          setOpen(!open);
          onOpen?.(!open);
        }}
      >
        <ChevronRight aria-hidden className={cn(open && "rotate-90")} /> {label}
      </Button>
      {open && children}
    </div>
  );
}
