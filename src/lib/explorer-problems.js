import { together } from "@/lib/together";

const words = (text) =>
  text
    .split(",")
    .map((word) => word.trim())
    .filter(Boolean);

/** The server names a parameter and a code. The page knows what was sent, so it can name the word that is wrong. */
export function wrongParameter(fields, values, type, parameters) {
  const [[name, code] = []] = Object.entries(fields ?? {});
  if (!parameters.some((parameter) => parameter.name === name)) return undefined;
  const { least, most } = parameters.find((parameter) => parameter.name === name);
  const say = (short, more = "") => ({ name, short, long: `${short}${more}` });

  if (code === "unknown_field" && type) {
    const has = ` It has ${together(type.fields)}.`;
    const sent = name === "sort" ? [values.sort.trim().replace(/^-+/, "")] : words(values[name]);
    const unknown = sent.find((word) => !type.fields.includes(word));
    if (unknown) return say(`${type.name} has no field called ${unknown}.`, type.fields.length ? has : "");
    if (name === "sort") {
      return say(
        `${type.name} has no order by ${sent[0]}.`,
        " Text, addresses, numbers, dates, and yes or no have an order.",
      );
    }
    return say("Write the names of fields with commas between them, such as title,slug.");
  }
  if (code === "out_of_range") return say(`Enter a whole number from ${least} to ${most}.`);
  if (code === "too_much") {
    return say("These entries point to more than 1,000 others.", " Use fewer levels or fewer entries on a page.");
  }
  if (code === "unknown") return say("This project does not have this language any more. Reload the page.");
  return say("This value was not accepted.");
}
