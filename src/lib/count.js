/** "1 website", "3 websites" or "3 entries". */
export const count = (number, one, many = `${one}s`) => `${number} ${number === 1 ? one : many}`;
