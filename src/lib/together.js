const list = new Intl.ListFormat("en-GB", { type: "conjunction" });

/** "One", "One and Two" or "One, Two and Three". */
export const together = (names) => list.format(names);
