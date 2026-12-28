# Contributing to the wiki++ manual

## Update the manual with the implementation

Every implementation change must update the relevant Markdown documentation under `docs/` in the same pull request. Include the steps to use or verify the change and any affected defaults, permissions or migration steps. A changelog entry alone is insufficient.

Add new pages to the navigation in `mkdocs.yml`. Link to a related page from the guide and check that examples work. Reviewers check the accuracy of the changes. CI checks that the pull request includes a documentation change and builds the manual in strict mode.

From the repository root, use Python 3.13 to build the manual.

```sh
python3.13 -m venv site/.venv
site/.venv/bin/python -m pip install --require-hashes --no-deps -r site/requirements.txt
site/.venv/bin/mkdocs build --strict
site/.venv/bin/mkdocs serve
```

Open the local address printed by MkDocs. The generated files in `site/build/` stay out of Git. Run `python3 site/require_docs.py origin/develop HEAD` to check a committed branch locally. The Documentation site workflow publishes the manual on GitHub Pages after a merge into `develop`. Set the Pages source to GitHub Actions and allow the `github-pages` environment to deploy from `develop`.
