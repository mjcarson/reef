// Plays the docs' asciinema casts: each image whose source is a .cast becomes asciinema's player, its
// poster what the image's alt text says the cast shows. Without the player, it becomes a link to the cast.
(function () {
    "use strict";
    // every cast a page draws as an image
    function mount() {
        var done = new Set();
        document.querySelectorAll('img[src$=".cast"]').forEach(function (img) {
            // mdbook wraps an image in a label that zooms it, with a copy: the label goes, once
            var spot = img.closest("label.checkbox-label") || img.closest(".img-wrapper") || img;
            if (done.has(spot)) {
                return;
            }
            done.add(spot);
            var src = img.getAttribute("src");
            var box = document.createElement("div");
            box.className = "docs-cast";
            box.title = img.getAttribute("alt") || "";
            spot.replaceWith(box);
            if (typeof AsciinemaPlayer === "undefined") {
                // a link, so the cast is still there to download
                var link = document.createElement("a");
                link.href = src;
                link.textContent = box.title || src;
                box.appendChild(link);
                return;
            }
            // the poster says what the cast shows, until it plays
            var poster = "data:text/plain,\r\n  \x1b[1;32m" + box.title + "\x1b[0m\r\n\r\n  \x1b[2mpress play\x1b[0m";
            AsciinemaPlayer.create(src, box, {
                fit: "width",
                idleTimeLimit: 2,
                poster: poster,
                terminalFontFamily: "'DejaVu Sans Mono', 'Ubuntu Mono', Menlo, Consolas, monospace",
            });
        });
    }
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", mount);
    } else {
        mount();
    }
})();
