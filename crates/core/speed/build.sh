#!/usr/bin/env bash
# Makes packyard-speed.jar and packyard-speed-hook.jar again after a change to the code here. Needs a JDK, 17 to 25.
# The jar is in Git, so that nobody else needs one.
set -euo pipefail
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
hook=$(mktemp -d)
trap 'rm -rf "$out" "$hook"' EXIT
# The game can still run on Java 8. Attach only runs on newer ones.
javac --release 8 -Xlint:-options -d "$hook" Hook.java
javac --release 8 -Xlint:-options -cp "$hook" -d "$out" Agent.java Patch.java
javac --release 9 -Xlint:-options --add-modules jdk.attach -d "$out" Attach.java
# With the code in it, a test can tell whether the jar was forgotten.
cp Agent.java Attach.java Patch.java "$out"
cp Hook.java "$hook"
jar --create --file packyard-speed-hook.jar --date 2026-01-01T00:00:00Z -C "$hook" .
jar --create --file packyard-speed.jar --manifest manifest.txt --date 2026-01-01T00:00:00Z -C "$out" .
