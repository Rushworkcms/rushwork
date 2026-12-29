import { FilePdfIcon, FileZipIcon, FilmStripIcon, SpeakerHighIcon } from "@phosphor-icons/react";

import { pictureAt } from "@/lib/media";

const ICONS = { video: FilmStripIcon, audio: SpeakerHighIcon };

/** A small square in front of the name. It has no text of its own, because the name stands beside it. */
export function MediaPicture({ media }) {
  if (media.kind === "image" && media.url) {
    return (
      <img
        src={pictureAt(media, 80)}
        alt=""
        width={40}
        height={40}
        loading="lazy"
        className="size-10 shrink-0 rounded-md bg-subtle object-cover"
      />
    );
  }
  const Icon = ICONS[media.kind] ?? (media.content_type === "application/pdf" ? FilePdfIcon : FileZipIcon);
  return (
    <span aria-hidden="true" className="grid size-10 shrink-0 place-items-center rounded-md bg-subtle text-muted">
      <Icon size={20} />
    </span>
  );
}
