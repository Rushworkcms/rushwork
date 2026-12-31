import { FilePdfIcon, FileZipIcon, FilmStripIcon, ImageIcon, MusicNotesIcon } from "@phosphor-icons/react";

import { cn } from "@/lib/cn";
import { pictureAt } from "@/lib/media";

const ICONS = { image: ImageIcon, video: FilmStripIcon, audio: MusicNotesIcon };

/** What stands for a file: the picture, a still one of a video, or an icon. */
const stillOf = (media) => (media.kind === "image" && media.url ? pictureAt(media, 80) : media.poster);

function Sign({ media, size }) {
  const Icon = ICONS[media.kind];
  if (Icon) return <Icon size={size} aria-hidden="true" />;
  const isPdf = media.content_type === "application/pdf";
  return isPdf ? <FilePdfIcon size={size} aria-hidden="true" /> : <FileZipIcon size={size} aria-hidden="true" />;
}

/** A small square in front of the name. It has no text of its own, because the name stands beside it. */
export function MediaPicture({ media }) {
  const still = stillOf(media);
  if (still) {
    return (
      <img
        src={still}
        alt=""
        width={40}
        height={40}
        loading="lazy"
        className="size-10 shrink-0 rounded-md bg-subtle object-cover"
      />
    );
  }
  return (
    <span aria-hidden="true" className="grid size-10 shrink-0 place-items-center rounded-md bg-subtle text-muted">
      <Sign media={media} size={20} />
    </span>
  );
}

/** The whole picture in a field of 4 to 3, never cropped. */
export function MediaTile({ media, className }) {
  const still = stillOf(media);
  return (
    <span
      className={cn("grid aspect-4/3 place-items-center overflow-hidden rounded-md bg-subtle text-muted", className)}
    >
      {still ? (
        <img
          src={still}
          srcSet={media.sizes?.length ? media.sizes.map(({ width, url }) => `${url} ${width}w`).join(", ") : undefined}
          sizes={media.sizes?.length ? "240px" : undefined}
          alt=""
          loading="lazy"
          // Dragging takes the file, and not the picture of it.
          draggable={false}
          className="size-full object-contain"
        />
      ) : (
        <Sign media={media} size={28} />
      )}
    </span>
  );
}
