let csrf;

async function csrfToken() {
  const response = await fetch("/api/v1/auth/csrf");
  if (!response.ok) throw response;
  csrf = (await response.json()).token;
}

/**
 * Sends a write to the Rust server. Returns `{ data }` or `{ error }`, and never throws.
 * The token lives in memory only. It belongs to one session, so after a sign-in the first try fails and gets a new one.
 */
export async function send(method, path, body) {
  try {
    for (const lastTry of [false, true]) {
      if (!csrf) await csrfToken();
      const response = await fetch(`/api/v1${path}`, {
        method,
        headers: { "content-type": "application/json", "x-csrf-token": csrf },
        body: body && JSON.stringify(body),
      });
      const answer = await response.json().catch(() => undefined);
      if (response.ok) return { data: answer ?? {} };
      const error = answer?.error ?? { code: "offline" };
      if (error.code !== "csrf_failed" || lastTry) return { error };
      csrf = undefined;
    }
  } catch (problem) {
    if (problem instanceof Response) {
      const answer = await problem.json().catch(() => undefined);
      if (answer?.error) return { error: answer.error };
    }
  }
  return { error: { code: "offline" } };
}

/** Reads for the page that is open. Returns `{ data }` or `{ error }`, and never throws. */
export async function get(path) {
  try {
    const response = await fetch(`/api/v1${path}`);
    const answer = await response.json();
    return response.ok ? { data: answer } : { error: answer.error ?? { code: "offline" } };
  } catch {
    return { error: { code: "offline" } };
  }
}
