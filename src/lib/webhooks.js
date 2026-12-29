/** The words for each event. The names are those of the server. */
export const EVENTS = [
  ["entry.published", "An entry is published", "A website that keeps finished pages can build this one again."],
  ["entry.unpublished", "An entry is taken offline"],
  ["entry.created", "An entry is created"],
  ["entry.saved", "A new version of an entry is saved", "Each save of a draft, so there can be many."],
  ["entry.deleted", "An entry is deleted"],
  ["entry.restored", "A deleted entry is restored"],
  ["review.asked", "Someone asks for a review"],
  ["review.decided", "A version is approved, or needs changes"],
];

const NAMES = Object.fromEntries([...EVENTS, ["webhook.test", "Test message"]]);

export const eventName = (event) => NAMES[event] ?? event;

export const WEBHOOK_WORDS = {
  url: {
    required: ["Type the address.", "Type the address"],
    invalid_url: [
      "This is no full address. It looks like https://www.example.com/api/rushwork, without a password and without #.",
      "Enter a full address",
    ],
    only_https: ["The address must start with https://.", "Use an address with https://"],
    too_long: ["Use at most 2000 characters.", "Use a shorter address"],
  },
  events: { required: ["Choose at least one event.", "Choose an event"] },
};
