// A card's answers and what the page sends for each (GitHub issue 85).
//
// How a card's words are sent: a card's box for words had a send of its
// own, ANSWER and Enter, that wrote the words to the card's row and left
// the card open with its buttons. On 2026-12-01 the owner answered five
// cards that way, two of them with "YES" and "acceptable": each row went
// back to a worker and nothing landed. The words now go only with the
// button the person presses, in the one request that answers the card. To
// say something without answering, the person writes on the card's row
// (the row's link on the card opens it).
//
// The card as built to the mock the owner approved on 2026-12-01: a short
// id, its kind, one question, what yes does, two primary answers (YES,
// worded for the kind, and NO), and a quieter line under them: KEEP IT AND
// FIX THIS (opens the words box, whose own button sends it), NOT NEEDED
// ANY MORE and MORE. What each control is, when a card offers it and what
// it posts is decided here, where node can test it without a browser.

/** The answers POST /api/asks/ID takes: yes, no, fix (KEEP IT AND FIX
 * THIS: nothing lands, the change is kept, a worker takes up the words)
 * and not_needed (NOT NEEDED ANY MORE: the card and its row are closed). */
export const ANSWERS = ["yes", "no", "fix", "not_needed"];

/** What a press of the control for `answer` on a card sends to POST
 * /api/asks/ID, with the `words` in its box: `{answer, words?,
 * duplicate_of?}`. `o.duplicateOf` is the other card a NO names (DUPLICATE
 * OF). Null, so nothing is sent, for anything that is no control's answer
 * (nothing else sends a card's words), for a duplicate that isn't a NO,
 * and for a fix with no words: "fix this" needs a this. */
export function answerBody(answer, words = "", o = {}) {
  if (!ANSWERS.includes(answer)) return null;
  const said = String(words ?? "").trim();
  if (answer === "fix" && !said) return null;
  const body = { answer };
  if (o.duplicateOf) {
    if (answer !== "no") return null;
    body.duplicate_of = String(o.duplicateOf);
  }
  if (said) body.words = said;
  return body;
}

/** Whether the control for `answer` can be pressed with `words` in the
 * box and the card's request `sending` or not: nothing while an answer is
 * on its way (a second press would be a second answer), and KEEP IT AND
 * FIX THIS only once there are words. */
export function canSend(answer, words = "", sending = false) {
  return !sending && answerBody(answer, words) !== null;
}

/** What key `code` does in a card's words box: "leave" (Escape takes the
 * cursor out), "stay" (Enter: the browser's own action is stopped and
 * nothing is sent, the words wait for a button) or null (the key types). */
export function boxKey(code) {
  if (code === "Escape") return "leave";
  if (code === "Enter" || code === "NumpadEnter") return "stay";
  return null;
}

/** The kind of card `a` is, for its top line: the server's (`a.kind`,
 * gp_mcp::asks::kind_of), else from its command. */
export function cardKind(a) {
  if (a?.kind) return String(a.kind);
  const command = String(a?.command ?? "");
  if (command === "model gate") return a?.approval ? "POSE" : "GAME CHANGE";
  if (command === "tool gate") return "TOOLS CHANGE";
  if (command === "loop train") return "TRAIN";
  if (command === "theme generate") return "PAID PICTURES";
  return command ? command.toUpperCase() : "YOUR YES";
}

/** The word on the yes of a card of `kind`: what the yes does. A card of
 * paid pictures has its own (paidYes), which needs the card for its cost. */
export function yesWord(kind) {
  if (kind === "POSE") return "YES, USE IT";
  if (kind === "GAME CHANGE" || kind === "TOOLS CHANGE") return "YES, LAND IT";
  if (kind === "TRAIN") return "YES, LAND THEM";
  if (kind === "PAID PICTURES") return paidYes(null);
  return "YES";
}

/** The word on the yes of a card that pays for pictures (`a`, of kind
 * PAID PICTURES): what it pays, from the card's cost ("about $1.20 for 6
 * pictures"), and PAID, in the form every paid button has (GitHub issue
 * 115). The yes read only YES while the cost stood in the card's words. */
export function paidYes(a) {
  const cost = String(a?.cost ?? "").trim().replace(/[.\s]+$/, "");
  return `YES, PAY ${cost ? cost.toUpperCase() : "FOR THEM"} · PAID`;
}

/** Whether card `a` still asks: open, and nothing has run it. */
export const isAsking = (a) => !a?.ran && a?.state === "open";

/** The controls card `a` offers now, each `{word, answer, title}` or null
 * when the card doesn't offer it:
 *
 * - `yes` and `no`, the two primary answers;
 * - `fix`, KEEP IT AND FIX THIS: only on a card with a quest-log row
 *   (`a.row`), since its words go to a worker through the row;
 * - `notNeeded`, NOT NEEDED ANY MORE: on every card still asking, so no
 *   card is one the person can't close;
 * - `more`: true on every card, asking or answered (MORE and LESS).
 *
 * A card answered, running or finished offers no answer. The words come
 * from the server's list (`a.buttons`, gp_mcp::asks::buttons, the one list
 * gp's words about a card name too), else from the card's kind; but the
 * yes of a card that pays for pictures is the page's own (paidYes), since
 * the server's is a plain YES. */
export function cardControls(a) {
  const none = { yes: null, no: null, fix: null, notNeeded: null, more: true };
  if (!isAsking(a)) return none;
  const given = new Map((a.buttons ?? []).map((b) => [b.answer, b]));
  const of = (answer, word, title) => {
    const b = given.get(answer);
    return { word: b?.word ?? word, answer, title: b?.title ?? title };
  };
  const paid = cardKind(a) === "PAID PICTURES";
  return {
    yes: paid
      ? { word: paidYes(a), answer: "yes", title: `Lets your agent make this paid call, once${a.cost ? `: ${a.cost}` : ""}. The money is spent when it runs` }
      : of("yes", yesWord(cardKind(a)), "Let your agent do this, once"),
    no: of("no", "NO", "Nothing is done and the change is dropped; with words, its row goes back to its worker"),
    fix: a.row ? of("fix", "KEEP IT AND FIX THIS", "Nothing lands and the change is kept: a worker takes up what you write") : null,
    notNeeded: of("not_needed", "NOT NEEDED ANY MORE", "Closes the card and its row with your words. No worker starts"),
    more: true,
  };
}

/** The line under an open words box: what its own button does, and that
 * the card's other answers take the words too. */
export function boxHint(controls) {
  const others = [controls?.yes, controls?.no, controls?.notNeeded].filter(Boolean).map((b) => b.word);
  const too = others.length ? ` ${others.join(", ").replace(/, ([^,]*)$/, " and $1")} take these words too.` : "";
  return `Nothing lands. A worker takes up what you wrote. Words are sent only by a button.${too}`;
}

/** What the page says once the answer `answer` to a card saved (`out` is
 * the server's reply, `words` whether words went with it): each answer in
 * the words of its label, so the person sees what was done. */
export function answeredNote(answer, out = {}, words = false, gate = false) {
  const row = out.row ? String(out.row).split("/").slice(1).join("/") : "";
  if (out.on_main) return `Nothing to land: ${out.on_main}. The card is closed.`;
  if (answer === "not_needed") {
    return row ? `Closed as not needed any more: the card and ${row}. Nothing lands and no worker starts.` : "Closed as not needed any more. Nothing lands.";
  }
  if (answer === "fix") {
    return out.row_status === "next"
      ? `Kept, and nothing lands. ${row} goes to a worker with what you wrote.`
      : `Kept, and nothing lands. ${row || "Its row"} goes to a worker with what you wrote once the one on it stops.`;
  }
  if (answer === "yes") return gate ? "Landing it: the checks run first, and other landings wait." : "";
  if (answer === "no" && words && row) return `NO: nothing lands, and ${row} goes back to a worker with what you wrote.`;
  return "";
}

/** "asked 4 min ago", from when the card was made (or came back). */
export function cardAge(sinceMs, nowMs) {
  const s = Math.max(0, Math.floor((nowMs - (sinceMs ?? nowMs)) / 1000));
  if (s < 60) return "asked just now";
  const m = Math.floor(s / 60);
  if (m < 60) return `asked ${m} min ago`;
  const h = Math.floor(m / 60);
  if (h < 48) return `asked ${h} h ago`;
  return `asked ${Math.floor(h / 24)} days ago`;
}

/** A gate's message in the parts MORE shows, `[[label, text]]`: what
 * changes (up to `Expect:`), then its Expect, Checked and Not checked
 * parts where it has them. A message with none of them is one part. */
export function messageParts(message) {
  const text = String(message ?? "").trim();
  if (!text) return [];
  const marks = [["Expect:", "What to expect"], ["Checked:", "Checks"], ["Not checked:", "Not checked"]];
  const found = marks
    .map(([mark, label]) => {
      // "Checked:" is not the tail of "Not checked:".
      const at = mark === "Checked:" ? text.search(/(?<!Not )\bChecked:/) : text.indexOf(mark);
      return { mark, label, at };
    })
    .filter((m) => m.at >= 0)
    .sort((x, y) => x.at - y.at);
  const clean = (s) => s.trim().replace(/[\s;]+$/, "");
  const parts = [["What changes", clean(text.slice(0, found[0]?.at ?? text.length))]];
  found.forEach((m, i) => {
    parts.push([m.label, clean(text.slice(m.at + m.mark.length, found[i + 1]?.at ?? text.length))]);
  });
  return parts.filter(([, t]) => t);
}

/** The command of card `a` in full, as MORE shows it. */
export function commandLine(a) {
  const quote = (w) => (/^[\w@%+=:,./-]+$/.test(w) ? w : `'${String(w).replace(/'/g, "'\\''")}'`);
  return ["gp", ...String(a?.command ?? "").split(" ").filter(Boolean), ...(a?.argv ?? []).map((w) => quote(String(w)))].join(" ");
}

/** What a card's redraw depends on beside the card itself: whether its
 * words box and its MORE are open and whether its answer is on its way.
 * The page redraws its cards when this (with the cards) changes, and
 * builds each again from the kept state, so a poll's redraw loses neither
 * an open box nor what is typed in it. */
export function drawnState(id, s) {
  return [s.wording.has(id), s.open.has(id), s.sending.has(id)];
}

/** The value card `a`'s command was given for `flag`, or "". */
export function argOf(a, flag) {
  const argv = a?.argv ?? [];
  const i = argv.indexOf(flag);
  return i >= 0 ? String(argv[i + 1] ?? "").trim() : "";
}

/** The one question card `a` asks, in plain words; once answered, what it
 * is, as a statement. A card with a first line of its own (`a.line`,
 * gp_mcp::asks::line: a tool gate's patch and rows, a paid generate's
 * picture, model and cost) asks that. A model gate asks to land what the
 * person will see change (its --see sentence, never the commit's subject:
 * cards-must-say-what-changes). Any other card: from its command's
 * message (its game, then what changes, up to the first stop), else the
 * ask's own sentence. */
export function cardQuestion(a) {
  const asking = isAsking(a);
  const game = String(a?.game ?? "");
  const stop = (t) => `${t}${/[.!?]$/.test(t) ? "" : "."}`;
  const ask = (t) => `${String(t).replace(/[.!?]+$/, "")}?`;
  if (a?.line) return asking ? ask(a.line) : stop(a.line);
  let what = argOf(a, "--message").replace(new RegExp(`^${game}\\s*:\\s*`, "i"), "");
  what = what.split(/(?<=[a-z0-9)])[.;]\s|\s\(|: /)[0].trim();
  if (a?.command === "model gate") {
    const see = argOf(a, "--see");
    if (!see) return String(a.says ?? what);
    if (!asking) return stop(see);
    return ask(`${cardKind(a) === "POSE" ? "Use in" : "Land in"} ${game || "the game"}: ${see}`);
  }
  if (!what) return String(a?.says ?? "");
  const verb = a.command === "registry publish" ? "Publish" : "Allow";
  return asking ? `${verb} in ${game || "the game"}: ${what}?` : stop(what);
}

/** The short paragraph under card `a`'s question: what yes does (the
 * ask's own sentence, without the part its question already says) and
 * what answering pays for, or that it pays for nothing. */
export function cardSays(a) {
  let says = String(a?.says ?? "").trim();
  if (a?.command === "model gate" && argOf(a, "--see")) {
    const at = says.search(/(YES, )?LAND IT puts/);
    if (at > 0) says = says.slice(at);
  }
  if (says === cardQuestion(a)) says = "";
  const paid = a?.cost ? `Yes pays: ${a.cost}.` : "Nothing is paid for by answering.";
  return [says, paid].filter(Boolean).join(" ");
}
