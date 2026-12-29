import { get, send } from "@/lib/api-client";
import { generalProblem } from "@/lib/problems";

/** One file, several, and the end of a sentence about them. */
export const MEDIA_KINDS = {
  image: ["Picture", "Pictures", "JPEG, PNG, WebP or GIF"],
  video: ["Video", "Videos", "MP4 or WebM"],
  audio: ["Sound", "Sound", "MP3, M4A, Ogg or WAV"],
  file: ["Document", "Documents", "PDF, ZIP or an office file"],
};

const REFUSED = {
  unknown_kind: "Rushwork does not take this kind of file. SVG and HTML are refused because they can contain scripts.",
  incomplete: "The file did not arrive as a whole. Upload it again.",
  picture_too_large: "This picture is larger than 25 MB. Save it smaller and try again.",
  too_many_pixels: "This picture has more than 50 megapixels. Save it smaller and try again.",
  broken_picture: "This picture is damaged and cannot be opened. Export it again.",
};
export const refusedText = (code) => REFUSED[code] ?? "This file was not accepted.";

const UNITS = ["bytes", "KB", "MB", "GB"];
export function sizeText(bytes) {
  const step = Math.min(Math.floor(Math.log2(Math.max(bytes, 1)) / 10), UNITS.length - 1);
  return `${(bytes / 1024 ** step).toLocaleString("en-GB", { maximumFractionDigits: step > 1 ? 1 : 0 })} ${UNITS[step]}`;
}

/** The smallest copy that is still sharp at this width. */
export const pictureAt = ({ sizes, url }, width) => sizes.find((size) => size.width >= width)?.url ?? url;

const seconds = (count) => new Promise((done) => setTimeout(done, count * 1000));

/** The file goes straight to the storage, without cookies. `fetch` cannot tell how much was sent. */
function put(url, file, onSent) {
  return new Promise((done) => {
    const request = new XMLHttpRequest();
    request.open("PUT", url);
    request.upload.onprogress = ({ loaded, total }) => onSent(loaded / total);
    request.onload = () => done(request.status >= 200 && request.status < 300);
    request.onerror = () => done(false);
    // Without a type, the browser sends none. The server finds out by itself what the file is.
    request.send(file.slice(0, file.size, ""));
  });
}

/**
 * Uploads one file and waits until the server has checked it. Returns `{ media }` or `{ problem }`.
 * `tell` gets a number from 0 to 1 while the file is sent, and then "checking".
 */
export async function upload(base, file, mostBytes, tell) {
  if (!file.size) return { problem: "This file is empty." };
  if (file.size > mostBytes) return { problem: `This server takes files up to ${sizeText(mostBytes)}.` };
  const started = await send("POST", `${base}/media`, { name: file.name, bytes: file.size });
  if (started.error) {
    const { fields } = started.error;
    if (fields?.name)
      return { problem: "Rename this file. Its name is too long or has characters that cannot be shown." };
    return { problem: generalProblem(started.error, "uploads").text };
  }
  const { id, url } = started.data;
  if (!(await put(url, file, tell))) return { problem: "The storage did not take the file. Try again." };
  tell("checking");
  let answer = await send("POST", `${base}/media/${id}/uploaded`);
  for (let tries = 0; !answer.error && answer.data.state === "checking" && tries < 60; tries++) {
    await seconds(1);
    answer = await get(`${base}/media/${id}`);
  }
  if (answer.error) return { problem: generalProblem(answer.error).text };
  const { state, problem } = answer.data;
  if (state === "ready") return { media: answer.data };
  if (state === "refused") return { problem: refusedText(problem) };
  return { problem: "The check takes longer than usual. The file appears in the list once it is done." };
}
