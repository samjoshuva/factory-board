import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";

/** A figure the engine could not give: an em dash that says why, reachable by keyboard. */
export function Missing({ why, name }: { why: string; name: string }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span tabIndex={0} role="img" aria-label={`${name}: no figure yet. ${why}`} className="cursor-help rounded-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring">
          {"—"}
        </span>
      </TooltipTrigger>
      <TooltipContent className="max-w-64 whitespace-normal">{why}</TooltipContent>
    </Tooltip>
  );
}
