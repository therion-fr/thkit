// Language switch of the book: a button in the menu bar opens the same page in the other
// language, and keeps the choice for the root page (docs/book/index.html). Shared by the books of
// both languages, which are built side by side: <site>/en/… and <site>/fr/….
(() => {
    "use strict";

    const LANGUAGES = { en: "fr", fr: "en" };
    const KEY = "thkit-language";

    const current = document.documentElement.lang;
    const other = LANGUAGES[current];
    if (!other) {
        return;
    }

    // `path_to_root` is set by mdBook in each page: the root of the book of this language.
    const root = new URL(typeof path_to_root === "string" ? path_to_root : "./", location.href);
    const page = location.href.slice(root.href.length);
    const target = new URL(`../${other}/${page}`, root);

    try {
        localStorage.setItem(KEY, current);
    } catch {
        // Storage refused (private mode): the switch still works, the choice is not kept.
    }

    const link = document.createElement("a");
    link.href = target.href;
    link.className = "thkit-language";
    link.hreflang = other;
    link.lang = other;
    link.textContent = other.toUpperCase();
    link.title = other === "fr" ? "Lire cette page en français" : "Read this page in English";
    link.setAttribute("aria-label", link.title);
    link.addEventListener("click", () => {
        try {
            localStorage.setItem(KEY, other);
        } catch {
            // See above.
        }
    });

    const buttons = document.querySelector("#mdbook-menu-bar .right-buttons");
    if (buttons) {
        buttons.prepend(link);
    }
})();
