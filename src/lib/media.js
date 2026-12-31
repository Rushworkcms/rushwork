import { get, send } from "@/lib/api-client";
import { generalProblem } from "@/lib/problems";

/** One file, several, and the end of a sentence about them. */
export const MEDIA_KINDS = {
  image: ["Picture", "Pictures", "JPEG, PNG, WebP or GIF"],
  video: ["Video", "Videos", "MP4 or WebM"],
  audio: ["Sound", "Sound", "MP3, M4A, Ogg or WAV"],
  file: ["Document", "Documents", "PDF, ZIP or an office file"],
};

/** `in` would also find "toString". */
export const isKind = (word) => Object.hasOwn(MEDIA_KINDS, word ?? "");

const REFUSED = {
  unknown_kind: "Rushwork does not take this kind of file. SVG and HTML are refused because they can contain scripts.",
  incomplete: "The file did not arrive as a whole. Upload it again.",
  picture_too_large: "This picture is larger than 25 MB. Save it smaller and try again.",
  too_many_pixels: "This picture has more than 50 megapixels. Save it smaller and try again.",
  broken_picture: "This picture is damaged and cannot be opened. Export it again.",
  broken_archive: "This file is damaged and cannot be opened. Save it again and upload that.",
  unsafe_archive: "This ZIP file has names or links in it that lead out of its folder. Pack the files again.",
  archive_too_large: "This ZIP file holds too many files, or they are too large when unpacked. Split it.",
  has_macros: "Office files with macros are not accepted. Save it as .docx, .xlsx or .pptx and upload that.",
  not_an_office_file:
    "The name says that this is an office file, but it is a different one. Rename it or export it again.",
  infected: "The virus scanner found something in this file, so it was not kept.",
  not_scannable: "The virus scanner cannot look into all of this file. It is too large or holds too many files.",
  storage_full: "The project has no room left for this file. Delete some first.",
};
export const refusedText = (code) => REFUSED[code] ?? "This file was not accepted.";

export const SCANNER_SILENT = "The virus scanner does not answer. The file waits and is checked as soon as it does.";

const UNITS = ["bytes", "KB", "MB", "GB"];
export function sizeText(bytes) {
  const step = Math.min(Math.floor(Math.log2(Math.max(bytes, 1)) / 10), UNITS.length - 1);
  return `${(bytes / 1024 ** step).toLocaleString("en-GB", { maximumFractionDigits: step > 1 ? 1 : 0 })} ${UNITS[step]}`;
}

/** "0:48" or "1:02:10". */
export function lengthText(seconds) {
  const parts = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60];
  const [first, ...rest] = parts[0] ? parts : parts.slice(1);
  return [first, ...rest.map((part) => String(part).padStart(2, "0"))].join(":");
}

/** One line under the name: "Video, 0:48, 86 MB". */
export const factsOf = ({ kind, seconds, bytes }) =>
  [MEDIA_KINDS[kind]?.[0], seconds && lengthText(seconds), sizeText(bytes)].filter(Boolean).join(", ");

/** The smallest copy that is still sharp at this width. */
export const pictureAt = ({ sizes, url }, width) => sizes.find((size) => size.width >= width)?.url ?? url;

/** Where the browser saves a file from. The server sends it on to an address that ends after a while. */
export const downloadAt = (base, id) => `/api/v1${base}/media/${id}/file`;
export const zipAt = (base, ids) => `/api/v1${base}/media/zip?ids=${ids.join(",")}`;
export const MOST_AT_ONCE = 100;
export const LARGEST_ZIP = 2 * 1024 ** 3;

export const SORTS = { newest: "Newest first", name: "By name", largest: "Largest first" };
const ID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;
const isId = (value) => ID.test(value);
const PLACE = {
  q: Boolean,
  after: isId,
  folder: isId,
  tag: Boolean,
  kinds: isKind,
  sort: (word) => Object.hasOwn(SORTS, word) && word !== "newest",
  visibility: (word) => ["private", "public"].includes(word),
  unfiled: (word) => word === "true",
  trash: (word) => word === "true",
};

/** What a list shows, from its address: the folder, the filters and the page. Everything unknown is left out. */
export const readPlace = (given) =>
  Object.fromEntries(
    Object.entries(PLACE).flatMap(([name, fits]) =>
      typeof given[name] === "string" && fits(given[name]) ? [[name, given[name]]] : [],
    ),
  );

const withPlace = (path, place) => {
  const query = new URLSearchParams(Object.entries(place).filter(([, value]) => value));
  return `${path}${query.size ? `?${query}` : ""}`;
};
export const listAt = (base, { folder, trash, ...place } = {}) => {
  const inside = trash ? "/trash" : folder ? `/folders/${folder}` : "";
  return withPlace(`${base}/media${inside}`, place);
};
/** The file, with the list that stands beside it. */
export const fileAt = (base, id, place = {}) => withPlace(`${base}/media/${id}`, place);

/** The folders from the top down to this one. */
export function pathOf(folders, id) {
  const path = [];
  for (let at = folders.find((folder) => folder.id === id); at;) {
    path.unshift(at);
    const { parent } = at;
    at = folders.find((folder) => folder.id === parent);
  }
  return path;
}

/** Every folder in the order of the tree, as `{ id, name, depth, files, parent, inside }`. */
export function inOrder(folders, parent = null, depth = 0) {
  return folders
    .filter((folder) => (folder.parent ?? null) === parent)
    .flatMap((folder) => {
      const inside = inOrder(folders, folder.id, depth + 1);
      return [{ ...folder, depth, inside: inside.length }, ...inside];
    });
}

/** For a choice of a folder. `without` leaves out one with all that is in it. */
export const folderOptions = (folders, without) =>
  inOrder(folders)
    .filter(({ id }) => !without || !pathOf(folders, id).some((folder) => folder.id === without))
    .map(({ id }) => [
      id,
      pathOf(folders, id)
        .map(({ name }) => name)
        .join(" / "),
    ]);

const wait = (count) => new Promise((done) => setTimeout(done, count * 1000));

/** Straight to the storage, without cookies. `fetch` cannot tell how much was sent. */
function put(url, body, signal, onSent) {
  return new Promise((done) => {
    if (signal?.aborted) return done(false);
    const request = new XMLHttpRequest();
    const stop = () => request.abort();
    const end = (arrived) => {
      signal?.removeEventListener("abort", stop);
      done(arrived);
    };
    signal?.addEventListener("abort", stop);
    request.open("PUT", url);
    request.upload.onprogress = ({ loaded }) => onSent(loaded);
    request.onload = () => end(request.status >= 200 && request.status < 300);
    request.onerror = () => end(false);
    request.onabort = () => end(false);
    // Without a type, the browser sends none. The server finds out by itself what the file is.
    request.send(body);
  });
}

const PARTS_AT_ONCE = 3;
const TRIES = 3;
/** Time solves these, so nothing that was sent is given up for them. */
const passes = ({ code }) => ["offline", "unavailable", "internal", "too_many"].includes(code);

/** Sends what is missing of a large file. `sent.arrived` stays between two tries. Returns a problem, or nothing. */
async function putParts(base, file, sent, signal, tell) {
  const { id, parts, arrived } = sent;
  const numbers = Array.from({ length: parts.count }, (_, index) => index + 1);
  const missing = numbers.filter((number) => !arrived.has(number));
  const running = new Map();
  let problem;
  const say = () => {
    const bytes = [...arrived.values(), ...running.values()].reduce((sum, part) => sum + part, 0);
    tell(bytes / file.size);
  };

  async function sendPart(number) {
    const body = file.slice((number - 1) * parts.bytes, number * parts.bytes, "");
    for (let tries = 1; ; tries++) {
      // Each address works for 15 minutes, so every try gets its own.
      const { data, error } = await send("POST", `${base}/media/${id}/parts`, { number });
      if (error && !passes(error)) return { problem: generalProblem(error).text, over: true };
      const there =
        data &&
        (await put(data.url, body, signal, (bytes) => {
          running.set(number, bytes);
          say();
        }));
      running.delete(number);
      if (there) {
        arrived.set(number, body.size);
        return say();
      }
      if (signal?.aborted) return {};
      if (tries === TRIES) {
        const share = [...arrived.values()].reduce((sum, part) => sum + part, 0) / file.size;
        const why =
          error?.code === "too_many"
            ? generalProblem(error, "uploads").text
            : `The connection broke after ${Math.floor(share * 100)}%.`;
        return { problem: `${why} The parts that arrived are kept.` };
      }
      await wait(2 ** tries);
    }
  }
  async function work() {
    while (missing.length && !problem && !signal?.aborted) problem ??= await sendPart(missing.shift());
  }
  await Promise.all(Array.from({ length: PARTS_AT_ONCE }, work));
  return problem;
}

/** Removes an upload that leads to nothing, so its space is free again. The server also does it after a day. */
export const dropUpload = (base, id) => void send("DELETE", `${base}/media/${id}`);

const STOPPED = { stopped: true };

/**
 * Uploads one file and waits until the server has checked it.
 * Returns `{ media }`, `{ stopped }`, or `{ problem, again, sent }`. `again` says that another try can help, and `sent` goes into it.
 * `tell` gets a number from 0 to 1 while the file is sent, then "checking" or "scanner".
 */
export async function upload(base, file, { mostBytes, folder, replaces, sent, signal, tell }) {
  if (!file.size) return { problem: "This file is empty." };
  if (file.size > mostBytes) return { problem: `This server takes files up to ${sizeText(mostBytes)}.` };
  if (!sent) {
    const started = await send("POST", `${base}/media`, { name: file.name, bytes: file.size, folder, replaces });
    if (started.error) {
      const { code, fields } = started.error;
      if (fields?.name)
        return { problem: "Rename this file. Its name is too long or has characters that cannot be shown." };
      if (fields?.folder)
        return { problem: "The folder is no longer there. Open another one and upload the file there." };
      const again = passes(started.error) || code === "limit_reached";
      return { problem: generalProblem(started.error, "uploads").text, again };
    }
    sent = { ...started.data, arrived: new Map() };
  }
  const { id } = sent;
  if (signal?.aborted) return (dropUpload(base, id), STOPPED);

  if (sent.whole) {
    // Only the answer of the server was lost.
  } else if (sent.parts) {
    const { problem, over } = (await putParts(base, file, sent, signal, tell)) ?? {};
    if (over) dropUpload(base, id);
    if (problem) return { problem, again: true, sent: over ? undefined : sent };
  } else if (!(await put(sent.url, file.slice(0, file.size, ""), signal, (bytes) => tell(bytes / file.size)))) {
    if (!signal?.aborted) {
      dropUpload(base, id);
      return { problem: "The storage did not take the file. Try again.", again: true };
    }
  }
  if (signal?.aborted) return (dropUpload(base, id), STOPPED);
  sent.whole = true;

  tell("checking");
  let answer = await send("POST", `${base}/media/${id}/uploaded`);
  for (let tries = 0; !answer.error && answer.data.state === "checking" && tries < 120;) {
    const silent = answer.data.waits_for_scanner;
    tell(silent ? "scanner" : "checking");
    if (!silent) tries += 1;
    await wait(silent ? 10 : 1);
    if (signal?.aborted) return (dropUpload(base, id), STOPPED);
    const next = await get(`${base}/media/${id}`);
    // The check goes on without this page, so one lost answer is no problem.
    if (!next.error || !passes(next.error)) answer = next;
    else tries += 1;
  }
  if (answer.error)
    return { problem: generalProblem(answer.error).text, again: answer.error.code !== "not_found", sent };
  const { state, problem } = answer.data;
  if (state === "ready") return { media: answer.data };
  if (state === "refused") return { problem: refusedText(problem), again: problem === "incomplete" };
  return { problem: "The check takes longer than usual. The file appears in the list once it is done." };
}
