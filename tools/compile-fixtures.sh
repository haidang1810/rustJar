#!/bin/sh
# Compile test fixtures to CLDC-compatible class files (target 1.3: StringBuffer, no StringBuilder)
# and record the expected output from a real JVM next to each program.
set -e
cd "$(dirname "$0")/../crates/j2me-core/tests/fixtures"
javac -nowarn -Xlint:-options -encoding UTF-8 -source 1.3 -target 1.3 -cp ../../rt/rt.jar -d . *.java
for f in *.java; do
  c="${f%.java}"
  if grep -q "public static void main" "$f"; then
    java -cp . "$c" > "$c.expected" 2>/dev/null || true
  fi
done
