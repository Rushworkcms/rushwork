/** "1 website", "3 websites" or "3 entries". */
export const count = (number, one, many = `${one}s`) => `${number} ${number === 1 ? one : many}`;

/** Said above a list of problems that a check has found. */
export const toSolve = (many) =>
  `${many === 1 ? "One thing has" : `${many} things have`} to be solved first. Nothing was changed.`;
