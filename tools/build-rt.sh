#!/bin/sh
# Compile the Java part of the built-in class library (crates/j2me-core/rt/src) into rt.jar,
# which j2me-core embeds with include_bytes!. Run after editing any file under rt/src.
set -e
cd "$(dirname "$0")/../crates/j2me-core/rt"
rm -rf classes
mkdir classes
find src -name '*.java' > sources.txt
javac -nowarn -Xlint:-options -source 1.3 -target 1.3 -encoding UTF-8 -g:none -d classes @sources.txt
rm sources.txt
rm -f rt.jar
(cd classes && jar cfM ../rt.jar .)
rm -rf classes
echo "rt.jar: $(wc -c < rt.jar) bytes"
