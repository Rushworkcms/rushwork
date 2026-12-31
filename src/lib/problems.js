// Turns the codes of the server into words. The first text stands at the field, the second in the list at the top.
const FIELDS = {
  name: {
    required: ["Type your name.", "Type your name"],
    too_long: ["Use at most 80 characters.", "Use a shorter name"],
    invalid_name: [
      "This name has characters that cannot be shown. Type it by hand instead of pasting it.",
      "Type the name again",
    ],
  },
  email: {
    invalid_email: ["Enter a full email address, such as name@example.com.", "Enter a full email address"],
    same_email: ["This is already your address. Enter a different one.", "Enter a different address"],
  },
  password: {
    required: ["Type a password.", "Type a password"],
    too_short: ["Use at least 15 characters.", "Choose a longer password"],
    too_long: ["Use at most 128 characters.", "Choose a shorter password"],
    too_common: [
      "This password is easy to guess. Add words that have nothing to do with you, this site or each other.",
      "Choose a different password",
    ],
    leaked: [
      "This password appears in a known leak, so attackers try it first. Choose a different one.",
      "Choose a different password",
    ],
  },
  host: {
    required: ["Type the hostname.", "Type the hostname"],
    full_address: [
      "This is a full address. Leave out https:// and everything after the name.",
      "Enter only the hostname",
    ],
    wildcard: ["Add every name by itself. A star is not possible.", "Enter one hostname"],
    ip_address: ["This is a number address. Rushwork needs a name, such as www.example.com.", "Enter a hostname"],
    single_word: [
      "This name has only one part. Rushwork needs the full name, such as www.example.com.",
      "Enter the full hostname",
    ],
    invalid_host: ["This is no hostname. It looks like www.example.com.", "Enter a hostname"],
    too_long: ["This name is too long for DNS.", "Enter a shorter hostname"],
  },
};

/** For a field called `name` that names a thing and not a person. */
export const thingName = (what, most = 80) => ({
  name: {
    required: [`Type a name for the ${what}.`, `Type a name for the ${what}`],
    too_long: [`Use at most ${most} characters.`, "Use a shorter name"],
  },
});

/** The sentence about a project. */
export const DESCRIPTION = {
  description: { too_long: ["Use at most 160 characters.", "Use a shorter description"] },
};

/** Counts as the server does: one for each character, also for an emoji. */
export const longerThan = (most, text) => [...text.trim()].length > most;

const KIND = { new_email: "email", new_password: "password", website: "host" };

/** `own` are words of one form, in the same shape as FIELDS. They come first. */
export function fieldProblems(fields = {}, own = {}) {
  return Object.entries(fields).map(([name, code]) => {
    const [text, short] = own[name]?.[code] ??
      FIELDS[KIND[name] ?? name]?.[code] ?? ["This value was not accepted.", "Check this value"];
    return { name, text, short };
  });
}

/** For everything that does not belong to one field. `wait` marks a problem that time solves. */
export function generalProblem(error, what = "tries") {
  // Which limit, and how much of it is used. The server has written the numbers into the sentence.
  if (error.code === "limit_reached") return { text: error.message };
  // The same word stands for "too many tries", which time solves, and for "too many things", which it does not.
  if (error.code === "too_many" && !error.retry_after_seconds) return { text: error.message };
  if (error.code === "too_many") {
    const minutes = Math.ceil(error.retry_after_seconds / 60);
    const time =
      minutes < 90 ? `${minutes} ${minutes === 1 ? "minute" : "minutes"}` : `${Math.ceil(minutes / 60)} hours`;
    return { wait: true, text: `Too many ${what}. Try again in ${time}.` };
  }
  if (error.code === "offline") {
    return { text: "The server did not answer. Check your connection and try again. What you typed is still here." };
  }
  if (error.code === "unavailable") {
    return { wait: true, text: "The server is busy right now. Nothing was saved. Try again in a moment." };
  }
  if (error.code === "permission_denied") {
    return {
      text: "Your role in this project does not allow this. Someone may have changed it while this page was open.",
    };
  }
  if (error.code === "files_not_ready") {
    return { wait: true, text: "The files are still being copied to their new place. Try again in a moment." };
  }
  if (error.code === "project_archived") return { text: "This project is archived, so nothing in it can change." };
  if (error.code === "changed_meanwhile") {
    return {
      text: "Someone else saved this while the page was open. Reload the page to see their change. What you typed is still here.",
    };
  }
  if (error.code === "not_found") {
    return { text: "This is no longer there. Someone may have removed it while this page was open. Reload the page." };
  }
  if (error.code === "csrf_failed") {
    return { text: "This page was open for too long. Reload it and try again." };
  }
  return {
    text: `Something went wrong on our side. Try again. If it happens again, give your administrator this number: ${error.request_id}`,
  };
}
