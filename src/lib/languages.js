const names = new Intl.DisplayNames(["en"], { type: "language", fallback: "none" });

/** The English name of a language code, or the code itself. */
export function languageName(code) {
  try {
    return names.of(code) ?? code;
  } catch {
    return code;
  }
}
