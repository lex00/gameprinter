// How a card's words are sent (GitHub issue 85). A card's box for words
// had a send of its own, ANSWER and Enter, that wrote the words to the
// card's row and left the card open with its buttons. On 2026-12-01 the
// owner answered five cards that way, two of them with "YES" and
// "acceptable": each row went back to a worker and nothing landed. The
// words now go only with the button the person presses (LAND IT or YES,
// DON'T LAND IT YET, NO, or DUPLICATE OF), in the one request that answers
// the card. To say something without answering, the person writes on the
// card's row (FOR ROW opens it).

/** What a press of button `answer` ("yes", "no", or "keep": DON'T LAND IT
 * YET) on a card sends to POST /api/asks/ID, with the `words` in its box:
 * `{answer, keep_going?, words?, duplicate_of?}`. `o.duplicateOf` is the
 * other card a NO names (DUPLICATE OF). Null for anything that is no
 * button's answer: nothing else sends a card's words. */
export function answerBody(answer, words = "", o = {}) {
  if (!["yes", "no", "keep"].includes(answer)) return null;
  const body = { answer: answer === "keep" ? "no" : answer };
  if (answer === "keep") body.keep_going = true;
  if (o.duplicateOf) {
    if (answer !== "no") return null;
    body.duplicate_of = String(o.duplicateOf);
  }
  const said = String(words ?? "").trim();
  if (said) body.words = said;
  return body;
}

/** What key `code` does in a card's words box: "leave" (Escape takes the
 * cursor out), "stay" (Enter: the browser's own action is stopped and
 * nothing is sent, the words wait for a button) or null (the key types). */
export function boxKey(code) {
  if (code === "Escape") return "leave";
  if (code === "Enter" || code === "NumpadEnter") return "stay";
  return null;
}

/** The words shown in an empty box: which buttons send what is written
 * (`buttons`, the words on them) and, for a card with a row, where to
 * write without answering. */
export function boxHint(buttons, row = null) {
  const words = (buttons ?? []).map(String);
  const sent = words.length > 1 ? `${words.slice(0, -1).join(", ")} or ${words.at(-1)}` : words[0] ?? "your answer";
  const beside = row ? `; to say something without answering, write on its row (FOR ${String(row).toUpperCase()})` : "";
  return `What you write here goes with ${sent}${beside}`;
}
