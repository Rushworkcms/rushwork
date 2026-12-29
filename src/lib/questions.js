import { useRef, useState } from "react";
import { useRouter } from "next/navigation";

import { send } from "@/lib/api-client";
import { confirmAt } from "@/lib/confirm";
import { useNews } from "@/lib/news";
import { generalProblem } from "@/lib/problems";

const wordsOf = (button) => button.getAttribute("aria-label") ?? button.textContent;
const same = (words) => (button) => wordsOf(button) === words;

/**
 * For pages that ask in place before something is taken away.
 * `first` is the question that is open from the start, after coming back from the check of password and code.
 * `arrived` is the news to begin with.
 */
export function useQuestions(first = null, arrived = null) {
  const router = useRouter();
  const [asking, setAsking] = useState(first);
  const [news, setNews] = useNews(arrived);
  const opener = useRef(null);

  function ask(id, event) {
    const button = event.currentTarget;
    opener.current = { button, words: wordsOf(button) };
    setNews(null);
    setAsking(id);
  }

  function close() {
    setAsking(null);
    const { button, words } = opener.current ?? {};
    // Where the question replaced the opener, a new button with the same words stands there after drawing.
    requestAnimationFrame(() => {
      const again = button?.isConnected ? button : [...document.querySelectorAll("main button")].find(same(words));
      again?.focus();
    });
  }

  /**
   * Sends the answer. Returns the text of a problem, or nothing.
   * `done(data)` returns the news. `explain(error)` can return its own words. `at` is where to come back to after a check.
   */
  async function act(method, path, { body, done, explain, at } = {}) {
    const { data, error } = await send(method, path, body);
    if (error?.code === "not_signed_in") return void router.refresh();
    if (error?.code === "step_up_required" && at) return void window.location.assign(confirmAt(at));
    if (error) return explain?.(error) || generalProblem(error).text;
    const text = done(data);
    setAsking(null);
    if (text) setNews(text);
    router.refresh();
  }

  return { asking, news, setNews, ask, close, act, router };
}
