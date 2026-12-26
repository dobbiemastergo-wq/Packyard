#!/usr/bin/env bash
# Makes packyard-speed.jar again after a change to the code here. Needs a JDK, 17 to 25.
# The jar is in Git, so that nobody else needs one.
set -euo pipefail
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
# The game can still run on Java 8. Attach only runs on newer ones.
javac --release 8 -Xlint:-options -d "$out" Hook.java Agent.java Patch.java
javac --release 9 -Xlint:-options --add-modules jdk.attach -d "$out" Attach.java
# With the code in it, a test can tell whether the jar was forgotten.
cp ./*.java "$out"
jar --create --file packyard-speed.jar --manifest manifest.txt --date 2026-01-01T00:00:00Z -C "$out" .
