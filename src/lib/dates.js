const DAY = 86_400_000;

/** For a sentence, such as "Changed 9 days ago." Whole days need no time zone. */
export function daysAgo(date) {
  const days = Math.floor((Date.now() - new Date(date).getTime()) / DAY);
  if (days < 1) return "today";
  if (days < 30) return days === 1 ? "yesterday" : `${days} days ago`;
  return `on ${new Date(date).toLocaleDateString("en-GB", { dateStyle: "long", timeZone: "UTC" })}`;
}

/** A day without a time, as `2026-12-29`, for the end of a row. */
export function dayWords(day) {
  const words = daysAgo(`${day}T00:00:00Z`).replace(/^on /, "");
  return words[0].toUpperCase() + words.slice(1);
}

const time = (date) => date.toLocaleTimeString("en-GB", { timeStyle: "short" });

/** In the time zone of the person who reads it. */
export function moment(date, now) {
  const year = date.getFullYear() === now.getFullYear() ? undefined : "numeric";
  const full = `${date.toLocaleDateString("en-GB", { day: "numeric", month: "long", year })}, ${time(date)}`;
  if (date > now) {
    if (date.toDateString() === now.toDateString()) return `Today, ${time(date)}`;
    const tomorrow = new Date(now);
    tomorrow.setDate(now.getDate() + 1);
    return date.toDateString() === tomorrow.toDateString() ? `Tomorrow, ${time(date)}` : full;
  }
  const minutes = Math.floor((now - date) / 60_000);
  if (minutes < 1) return "Just now";
  if (minutes < 60) return `${minutes} ${minutes === 1 ? "minute" : "minutes"} ago`;
  if (date.toDateString() === now.toDateString()) return `Today, ${time(date)}`;
  if (date.toDateString() === new Date(now - DAY).toDateString()) return `Yesterday, ${time(date)}`;
  return full;
}
