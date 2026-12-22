import { useRef } from "react";
import { ImagePlus } from "lucide-react";

export type ImportImages = (nodeId: string | null, files: File[]) => Promise<void>;

// Validate locally and keep the original encoded bytes. Re-encoding through
// a canvas would change the image identifier used by Figma.
export async function readImageFile(file: File): Promise<string> {
  if (!/^image\/(png|jpeg|webp|gif)$/.test(file.type)) {
    throw new Error("Escolha um arquivo PNG, JPEG, WebP ou GIF.");
  }
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
  } catch {
    throw new Error(`Não foi possível abrir ${file.name}.`);
  } finally {
    URL.revokeObjectURL(url);
  }
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1]);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

export function ImagePicker({ label, nodeId, onImport }: {
  label: string;
  nodeId: string | null;
  onImport: ImportImages;
}) {
  const input = useRef<HTMLInputElement>(null);
  return (
    <>
      <input
        ref={input}
        type="file"
        hidden
        multiple={nodeId === null}
        accept="image/png,image/jpeg,image/webp,image/gif"
        onChange={(event) => {
          const files = Array.from(event.target.files ?? []);
          event.target.value = "";
          if (files.length) void onImport(nodeId, files);
        }}
      />
      <button
        type="button"
        className="inline-flex shrink-0 items-center gap-1.5 rounded-md border border-line bg-panel px-2 py-1 text-[11px] font-medium text-body hover:border-accent hover:text-accent"
        onClick={() => input.current?.click()}
      >
        <ImagePlus className="h-3.5 w-3.5" />
        {label}
      </button>
    </>
  );
}
