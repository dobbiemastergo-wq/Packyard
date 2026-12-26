# Names the caches of compiled libraries on the build machines: the version of Rust,
# and what is in Cargo.lock. Packyard's own version is left out of that, or else
# every release would start with compiling all the libraries again.
rust=$(rustc --version | cut -d' ' -f2)
libraries=$(tr -d '\r' < Cargo.lock | sed -E '/^name = "(packyard|packyard-seeds|modwright-core)"$/{n;d;}' | sha256sum | cut -c1-32)
echo "rust=$rust" >> "$GITHUB_OUTPUT"
echo "key=$rust-$libraries" >> "$GITHUB_OUTPUT"
