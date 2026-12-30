/** Written as people read it: 6,000. */
export const perMinute = (number) => number.toLocaleString("en-GB");

const USUAL_PER_MINUTE = 600;
/** What a new key gets. `most` is the limit of the project, which can be lower. */
export const usualPerMinute = (most) => Math.min(USUAL_PER_MINUTE, most);
export const limitHint = (most) => `From 1 to ${perMinute(most)}, the limit of this project.`;
const MOST_NETWORKS = 20;

/** For the answers of the server. Most problems are found before, with the line that has them. */
export const LIMIT_WORDS = {
  per_minute: {
    out_of_range: [
      "The limit of the project changed while this page was open. Reload the page.",
      "Reload the page, because the limit of the project changed",
    ],
  },
  networks: {
    too_many: [`Use at most ${MOST_NETWORKS} lines.`, "Use fewer networks"],
    invalid_network: ["One line is no address or network. It looks like 203.0.113.0/24.", "Check the networks"],
    every_address: ["One line stands for every address. Leave the field empty for that.", "Check the networks"],
    only_secret: ["Only a secret key can have allowed networks.", "Remove the networks"],
  },
};

const lines = (text = "") =>
  text
    .split("\n")
    .map((line) => line.trim())
    .map((text, index) => ({ text, line: index + 1 }))
    .filter(({ text }) => text);

/** Both "6000" and "6,000" are fine. Everything else gives nothing. */
export function wholeNumber(text) {
  const digits = /^\d{1,3}(,\d{3})+$/.test(text.trim()) ? text.replaceAll(",", "") : text.trim();
  return /^\d{1,7}$/.test(digits) ? Number(digits) : null;
}

export const limitsOf = ({ per_minute, networks }) => ({
  per_minute: wholeNumber(per_minute),
  networks: lines(networks).map(({ text }) => text),
});

const FOUR_NUMBERS = /^\d+\.\d+\.\d+\.\d+$/;

function isLongAddress(address) {
  try {
    return address.includes(":") && Boolean(new URL(`http://[${address}]/`));
  } catch {
    return false;
  }
}

/** What is wrong with one line, or nothing. The server looks again and decides. */
function problemOf(text) {
  const [address, size, ...rest] = text.split("/");
  const looksRight = "It looks like 203.0.113.7, 203.0.113.0/24 or 2001:db8::/32.";
  if (rest.length > 0) return `is no network: ${text}. ${looksRight}`;
  const short = FOUR_NUMBERS.test(address);
  if (short && address.split(".").some((part) => Number(part) > 255)) {
    return `is no address: ${address}. Each part goes from 0 to 255.`;
  }
  if (!short && !isLongAddress(address)) return `is no address: ${text}. ${looksRight}`;
  if (size === undefined) return undefined;
  const most = short ? 32 : 128;
  if (!/^\d{1,3}$/.test(size) || Number(size) > most) {
    return `is no network: ${text}. The number after the slash goes from 1 to ${most}.`;
  }
  return Number(size) === 0 ? `stands for every address: ${text}. Leave the field empty for that.` : undefined;
}

/** For `check` of a form. A key keeps what it already has, also when the limit of the project went below it. */
export const wrongLimit =
  (most) =>
  ({ per_minute, networks }) => {
    const number = wholeNumber(per_minute);
    if (!number || number > most) {
      return { name: "per_minute", text: `Enter a whole number from 1 to ${perMinute(most)}.` };
    }
    const all = lines(networks);
    for (const { text, line } of all) {
      const problem = problemOf(text);
      if (problem) return { name: "networks", text: `Line ${line} ${problem}` };
    }
    if (all.length > MOST_NETWORKS) return { name: "networks", text: LIMIT_WORDS.networks.too_many[0] };
  };
