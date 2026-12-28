"""Require an accompanying manual update in implementation pull requests."""

import subprocess
import sys
from pathlib import PurePosixPath


def changed(base, head, filters):
    output = subprocess.check_output([
        "git", "diff", "--name-only", "-z", "--no-renames",
        f"--diff-filter={filters}", f"{base}...{head}", "--",
    ])
    return [PurePosixPath(path.decode(errors="replace")) for path in output.split(b"\0") if path]


def implementation(path):
    if path.suffix == ".md" or {"tests", "test", "fixtures", "__tests__"}.intersection(path.parts):
        return False
    if ".test." in path.name or ".spec." in path.name or path.name.startswith("test_"):
        return False
    return path.parts[0] in {
        "apps", "crates", "packages", "agent-kit", "libraries", "tools", "deploy",
        "migrations", "Cargo.toml", "package.json", "Dockerfile", "docker-compose.yml",
    }


def main(base, head):
    code = [path for path in changed(base, head, "AMDT") if implementation(path)]
    if code and not any(path.parts[0] == "docs" and path.suffix == ".md"
                        for path in changed(base, head, "AM")):
        sys.exit(f"{code[0]} changed. Update the relevant guide under docs/ in the same PR.")


if __name__ == "__main__":
    main(*sys.argv[1:])
