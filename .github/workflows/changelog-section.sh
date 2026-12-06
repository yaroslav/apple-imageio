#!/bin/sh
# Prints the section of CHANGELOG.md for one version: everything between
# its "## X.Y.Z ..." heading and the next "## " heading. Fails when the
# section is missing or empty, since releasing a version the changelog
# does not describe is a mistake, not a formality.
#
# Usage: changelog-section.sh <version>
set -e

version="$1"
if [ -z "$version" ]; then
  echo "usage: changelog-section.sh <version>" >&2
  exit 2
fi

notes=$(awk -v version="$version" '
  /^## / { grab = ($2 == version); next }
  grab { print }
' CHANGELOG.md)

# Without the blank lines before and after it.
notes=$(printf '%s\n' "$notes" | awk '
  NF { found = 1 }
  found { lines[++n] = $0; if (NF) last = n }
  END { for (i = 1; i <= last; i++) print lines[i] }
')

if [ -z "$notes" ]; then
  echo "CHANGELOG.md has no section for $version: add one first" >&2
  exit 1
fi
printf '%s\n' "$notes"
