// The element of a step: a function of what the scenario wrote. `@name` is the
// element with that `data-testid`, `text=Send` the innermost one whose text is
// "Send", `label=Email` the field of that `<label>` or `aria-label`, and anything
// else a CSS selector. Of several, the first visible one is chosen.
(query) => {
  const norm = (s) => s.replace(/\s+/g, " ").trim();
  const text = (prefix) => query.startsWith(prefix) && norm(query.slice(prefix.length));
  // As the step then waits for: a box, and not `visibility: hidden`.
  const shown = (el) => el.getClientRects().length > 0 && getComputedStyle(el).visibility === "visible";
  const first = (all) => all.find(shown) ?? all[0] ?? null;
  // An element with `display: contents` has no box of its own: its parent is used.
  const boxed = (el) => {
    while (el.parentElement && getComputedStyle(el).display === "contents") el = el.parentElement;
    return el;
  };
  const inOrder = (all) =>
    [...new Set(all)].sort((a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1));

  if (query.startsWith("@")) {
    return document.querySelector(`[data-testid="${CSS.escape(query.slice(1))}"]`);
  }

  const wanted = text("text=");
  if (wanted) {
    const all = [document.body, ...document.body.querySelectorAll("*")].filter(
      (el) => !["SCRIPT", "STYLE", "TEMPLATE"].includes(el.tagName) && norm(el.textContent) === wanted,
    );
    const innermost = all.filter((el) => !all.some((other) => other !== el && el.contains(other)));

    // Visible if its box is, and the text itself is not `visibility: hidden`.
    const seen = (el) => shown(boxed(el)) && getComputedStyle(el).visibility === "visible";
    const ordered = inOrder(innermost);
    const match = ordered.find(seen) ?? ordered[0] ?? null;

    return match && seen(match) ? boxed(match) : match;
  }

  const label = text("label=");
  if (label) {
    // Without the text of the field itself, such as the options of a <select>.
    const own = (el) => {
      const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
      let all = "";
      while (walker.nextNode()) if (!el.control?.contains(walker.currentNode)) all += walker.currentNode.data;
      return norm(all);
    };
    const labelled = [...document.querySelectorAll("label")].filter((l) => l.control && own(l) === label).map((l) => l.control);
    const named = [...document.querySelectorAll("[aria-label]")].filter((el) => norm(el.getAttribute("aria-label")) === label);

    return first(inOrder([...labelled, ...named]));
  }

  return document.querySelector(query);
}
