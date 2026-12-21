// The element of a step: a function of what the scenario wrote. `@name` is the
// element with that `data-testid`, `text=Send` the innermost one whose text is
// "Send", `label=Email` the field of that `<label>` or `aria-label`, and anything
// else a CSS selector. Of several, the first one on screen is chosen.
(query) => {
  const norm = (s) => s.replace(/\s+/g, " ").trim();
  const shown = (el) => el.getClientRects().length > 0 && getComputedStyle(el).visibility === "visible";
  const first = (all) => all.find(shown) ?? all[0] ?? null;
  const text = (prefix) => query.startsWith(prefix) && norm(query.slice(prefix.length));

  if (query.startsWith("@")) {
    return document.querySelector(`[data-testid="${CSS.escape(query.slice(1))}"]`);
  }

  const wanted = text("text=");
  if (wanted) {
    const all = [...document.body.querySelectorAll("*")].filter(
      (el) => !["SCRIPT", "STYLE", "TEMPLATE"].includes(el.tagName) && norm(el.textContent) === wanted,
    );

    return first(all.filter((el) => !all.some((other) => other !== el && el.contains(other))));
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

    return first([...labelled, ...named]);
  }

  return document.querySelector(query);
}
