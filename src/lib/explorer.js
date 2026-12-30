import { send } from "@/lib/api-client";

const ROOT = "/delivery/v1";

/**
 * The address for these values, with only what differs from the usual. Commas stay readable, because the server splits
 * lists there. Everything that a shell or an address reads differently is escaped.
 */
export function addressOf({ path, parameters }, values) {
  const escaped = (value) => encodeURIComponent(value).replaceAll("%2C", ",").replaceAll("!", "%21");
  const filled = ({ name, usual }) => {
    const value = values[name]?.trim();
    return value && value !== String(usual ?? "") ? value : "";
  };
  const query = parameters
    .filter(({ where }) => where === "query")
    .flatMap((parameter) => (filled(parameter) ? [`${parameter.name}=${escaped(filled(parameter))}`] : []));
  const place = path.replace(/\{(\w+)\}/g, (whole, name) =>
    values[name]?.trim() ? escaped(values[name].trim()) : whole,
  );
  return `${ROOT}${place}${query.length ? `?${query.join("&")}` : ""}`;
}

/** A pass is asked for only when it is needed, and lives in this function only. */
export function passes(base, environment) {
  let known;
  return {
    async get() {
      if (known && new Date(known.ends_at) - Date.now() > 30_000) return { pass: known.pass };
      const { data, error } = await send("POST", `${base}/explorer/pass`, { environment });
      known = data;
      return { pass: data?.pass, error };
    },
    forget: () => (known = undefined),
  };
}

/** Asks as a website would, and measures it. */
export async function ask(address, pass) {
  const started = performance.now();
  try {
    const response = await fetch(address, {
      headers: { authorization: `Bearer ${pass}` },
      // The pass is enough, and nothing of the answer stays in the browser.
      credentials: "omit",
      cache: "no-store",
      redirect: "error",
    });
    const text = await response.text();
    const took = Math.round(performance.now() - started);
    return {
      ...{ status: response.status, took, bytes: new Blob([text]).size },
      number: response.headers.get("x-request-id"),
      ...readable(text),
    };
  } catch {
    return { status: 0 };
  }
}

function readable(text) {
  try {
    const body = JSON.parse(text);
    return { body, text: JSON.stringify(body, null, 2) };
  } catch {
    return { text };
  }
}
