// The element of a step: a function of what the scenario wrote. `@name` is the
// element with that `data-testid`, `text=Send` the innermost one whose text is
// "Send", `label=Email` the field of that `<label>` or `aria-label`, and anything
// else a CSS selector. Of several, the first one on screen is chosen.
(query) => {
  const norm = (s) => s.replace(/\s+/g, " ").trim();
  const text = (prefix) => query.startsWith(prefix) && norm(query.slice(prefix.length));
  // Not hidden, out of the page sideways, or cut off by an ancestor, such as
  // the copy of a button in a closed menu.
  const shown = (el) => {
    const r = el.getBoundingClientRect();
    const css = { checkOpacity: true, checkVisibilityCSS: true, opacityProperty: true, visibilityProperty: true };
    if (el.checkVisibility?.(css) === false) return false;
    if (r.width === 0 || r.height === 0 || r.right <= 0 || r.left >= document.documentElement.clientWidth) return false;
    for (let a = el.parentElement; a; a = a.parentElement) {
      if (!/hidden|clip/.test(getComputedStyle(a).overflow)) continue;
      const c = a.getBoundingClientRect();
      if (r.right <= c.left || r.left >= c.right || r.bottom <= c.top || r.top >= c.bottom) return false;
    }
    return true;
  };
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
    const all = [...document.body.querySelectorAll("*")].filter(
      (el) => !["SCRIPT", "STYLE", "TEMPLATE"].includes(el.tagName) && norm(el.textContent) === wanted,
    );
    const innermost = all.filter((el) => !all.some((other) => other !== el && el.contains(other)));

    return first(inOrder(innermost.map(boxed)));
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
