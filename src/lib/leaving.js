import { useEffect, useState } from "react";

/** Catches a click on a link while something is not saved. Closing the window is asked by the browser itself. */
export function useLeaving(unsaved) {
  const [leaving, setLeaving] = useState(null);
  useEffect(() => {
    if (!unsaved) return;
    const ask = (event) => {
      const link = event.target.closest?.("a[href]");
      const other = event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0;
      if (!link || other || link.target === "_blank" || link.closest("[contenteditable]")) return;
      if (link.getAttribute("href").startsWith("#")) return;
      event.preventDefault();
      event.stopPropagation();
      setLeaving(link.getAttribute("href"));
      window.scrollTo({ top: 0 });
    };
    const warn = (event) => event.preventDefault();
    document.addEventListener("click", ask, true);
    window.addEventListener("beforeunload", warn);
    return () => {
      document.removeEventListener("click", ask, true);
      window.removeEventListener("beforeunload", warn);
    };
  }, [unsaved]);
  return [leaving, setLeaving];
}
