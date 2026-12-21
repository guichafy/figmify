import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink } from "lucide-react";
import type { StorybookStoryEntry } from "../types";

export function OpenStory({ story }: { story: StorybookStoryEntry }) {
  const [failed, setFailed] = useState(false);

  const open = async () => {
    setFailed(false);
    try {
      await openUrl(story.iframeUrl);
    } catch {
      setFailed(true);
    }
  };

  return (
    <div className="flex max-w-full flex-col items-center gap-1">
      <button
        type="button"
        onClick={() => void open()}
        className="flex items-center gap-1.5 rounded-md px-2 py-1.5 text-xs font-medium text-accent hover:bg-selected"
      >
        {story.externalPreviewOnly ? "Abrir no navegador" : "Abrir story"}
        <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
      </button>
      {failed && (
        <p role="alert" className="max-w-xs select-text break-all text-xs text-danger">
          Não foi possível abrir. Copie o link e cole no navegador. {story.iframeUrl}
        </p>
      )}
    </div>
  );
}

export function StoryPreview({ story, className }: { story: StorybookStoryEntry; className: string }) {
  if (story.externalPreviewOnly) {
    return (
      <div className="flex h-full w-full flex-1 flex-col items-center justify-center gap-2 overflow-auto bg-panel p-4 text-center">
        <p className="max-w-sm text-sm font-medium text-ink">{story.title} / {story.name}</p>
        <p className="max-w-xs text-xs leading-relaxed text-muted">
          Este Storybook bloqueia a prévia incorporada no Vibe Web.
        </p>
        <OpenStory key={story.iframeUrl} story={story} />
      </div>
    );
  }

  return (
    <iframe
      title={`Storybook preview: ${story.title} - ${story.name}`}
      src={story.iframeUrl}
      className={className}
    />
  );
}
