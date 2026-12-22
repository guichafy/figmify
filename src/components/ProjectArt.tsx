import { ArrowDownToLine, MousePointer2, Plus } from "lucide-react";
import type { ProjectSource } from "../lib/projects";

/** Miniatures of the three starting points, drawn at the same scale. */
export function ProjectArt({ mode }: { mode: ProjectSource["mode"] }) {
  if (mode === "blank") {
    return (
      <div className="project-art figmify-canvas-grid" aria-hidden="true">
        <div className="relative grid h-[82px] w-[134px] place-items-center border-[1.5px] border-accent bg-panel text-accent">
          {["-top-1 -left-1", "-top-1 -right-1", "-bottom-1 -left-1", "-bottom-1 -right-1"].map(position =>
            <span key={position} className={`absolute size-[7px] border border-accent bg-panel ${position}`} />
          )}
          <Plus strokeWidth={1.6} size={28} />
          <MousePointer2 className="absolute -right-5 -bottom-4 rotate-6 fill-accent text-panel drop-shadow-sm" size={36} strokeWidth={1.6} />
        </div>
      </div>
    );
  }
  if (mode === "template") {
    return (
      <div className="project-art bg-component/8" aria-hidden="true">
        <div className="relative mr-4 h-[92px] w-[146px] overflow-hidden rounded-lg border border-component/25 bg-panel shadow-control">
          <div className="flex h-[17px] items-center gap-[3px] border-b border-component/15 pl-2">
            {[1, 2, 3].map(n => <span key={n} className="size-1 rounded-full bg-component/40" />)}
          </div>
          <div className="flex h-full">
            <div className="w-8 space-y-1.5 bg-component/10 px-1.5 pt-2">
              <div className="h-1 rounded bg-component/70" />
              <div className="h-1 rounded bg-component/25" />
              <div className="h-1 rounded bg-component/25" />
            </div>
            <div className="flex-1 p-2">
              <div className="mb-2 h-1.5 w-11 rounded-sm bg-component/60" />
              <div className="flex h-11 items-end gap-1 rounded bg-component/10 px-2 py-1.5">
                {[32, 57, 43, 80, 68, 98, 78].map(h =>
                  <span key={h} className="flex-1 rounded-t-[2px] bg-component/60" style={{ height: `${h}%` }} />
                )}
              </div>
            </div>
          </div>
        </div>
        <div className="absolute top-1/2 left-1/2 flex translate-x-1 translate-y-3 gap-1.5 rounded-lg border border-component/15 bg-panel p-2 shadow-popover">
          {["#7945D8", "#A58CF3", "#5C8DFF", "#43C9AD"].map(color =>
            <span key={color} style={{ background: color }} className="size-3.5 rounded-full" />
          )}
        </div>
      </div>
    );
  }
  return (
    <div className="project-art bg-success/7" aria-hidden="true">
      <div className="relative grid h-[98px] w-[79px] -rotate-6 place-content-center rounded-[10px] border border-success/25 bg-panel shadow-control">
        <svg viewBox="0 0 32 48" width="32" height="48">
          <path d="M8 0h8v16H8A8 8 0 0 1 8 0" fill="#F24E1E" />
          <path d="M16 0h8a8 8 0 0 1 0 16h-8Z" fill="#FF7262" />
          <path d="M8 16h8v16H8a8 8 0 0 1 0-16" fill="#A259FF" />
          <circle cx="24" cy="24" r="8" fill="#1ABCFE" />
          <path d="M8 32h8v8a8 8 0 1 1-8-8" fill="#0ACF83" />
        </svg>
        <span className="absolute -right-4 -bottom-2 grid size-9 rotate-6 place-items-center rounded-full border-2 border-panel bg-success text-panel shadow-control">
          <ArrowDownToLine size={18} strokeWidth={2.3} />
        </span>
      </div>
    </div>
  );
}
