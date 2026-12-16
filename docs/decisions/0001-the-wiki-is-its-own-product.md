# 1. The wiki is its own product, beside lonely-chart

Accepted by the owner on 2026-12-15.

lonely-wiki has its own repository and uses lonely-chart through its command line: `build --html --play-only` checks a story and writes one page that plays alone.

**Why.** lonely-chart adds a dependency only when one of its golden presentations needs it, and a wiki needs many that a presentation does not. The command line is already a stable door between them, and needs no published package.

**What it costs.** Each story carries the whole player, about 600 KB. The frame cannot tell the wiki which shape was selected.
