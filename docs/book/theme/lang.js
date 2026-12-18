// Language switch of the book: a button in the menu bar opens the same page in the other
// language, and keeps the choice for the root page (docs/book/index.html). Shared by the books of
// both languages, which are built side by side: <site>/en/… and <site>/fr/….
// Also writes the commit of the build at the foot of each page.
(() => {
    "use strict";

    const LANGUAGES = { en: "fr", fr: "en" };
    const KEY = "thkit-language";
    // Replaced by tools/book-build.sh with the commit of the build; left as is by `mdbook serve`.
    const REVISION = "@THKIT_REVISION@";
    // The public mirror: the forge asks for a login.
    const COMMITS = "https://github.com/therion-fr/thkit/commit/";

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

    const main = document.querySelector("#mdbook-content main");
    if (main && /^[0-9a-f]{40}$/.test(REVISION)) {
        const foot = document.createElement("p");
        foot.className = "thkit-revision";
        foot.append(current === "fr" ? "Version du commit " : "Version of the commit ");
        const commit = document.createElement("a");
        commit.href = COMMITS + REVISION;
        commit.textContent = REVISION.slice(0, 8);
        foot.append(commit, ".");
        main.append(foot);
    }
})();
