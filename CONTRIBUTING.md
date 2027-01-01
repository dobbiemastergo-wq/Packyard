# Helping with Packyard

**Did Minecraft crash?** Packyard helps you with that itself, so it doesn't need an issue. Open the pack to see what most likely went wrong and how to fix it. If the crash doesn't say, press **Find the broken mod** there.

**Is something wrong in Packyard itself?** [Open an issue](https://github.com/dobbiemastergo-wq/Packyard/issues/new/choose). For example, a button does nothing, or Packyard names the wrong mod.

**Have an idea?** Open an issue for that too, before you build something large.

**Changing the code?** The [README](README.md#development) explains how to run the app and its tests. Before you open a pull request, run:

```sh
npm run build
npm test
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Nothing new should just appear. Pages and tabs slide all the way in from the side they are on (above or below in a list that goes down) while the old one slides out, and popups, menus and cards can be seen sliding all the way in. `src/motion.ts` and the movement in `src/styles.css` do this for most things, so check that what you add moves that way too, without jumping.

When to run the full tests, which install Packyard on Windows and use it:

- **Only text changed**, such as guides or the website: never before merging.
- **Most changes:** not before merging. The fast checks are enough, and `main` runs the full tests afterwards.
- **Risky changes**, to worlds, backups, updates or installing: before merging. Give the pull request the `full tests` label.

Colours come from [src/styles.css](src/styles.css), never from a page itself, so that everything follows the light theme and the colour someone picked. Fill with `--accent`, and use `--mark` for lines, icons and text in that colour.

Sizes come from there too, so that every page looks like the same app:

- Text is `--small`, `--body`, `--strong`, `--title` or `--large`. Only the pack's name at the top of the home page is `--huge`.
- Corners are `--round-s` for marks, `--round` for controls, `--round-m` for rows and cards, and `--round-l` for panels and dialogs.
- Panels, cards and rows have a thin `--edge` around them. Fields and choices have a `--line`.
- One button on a page is `primary`: what someone most likely came to do. Others are plain, or `quiet` when they are rarely needed.
- Parts of a page are `page-tabs`. A choice between two or three things sits in one box, as in Settings.

Texts in the app are short and plain, and say what happens instead of how it works. A line under a title is only for what the title and the button next to it don't say already.

## Keep the website and README current

These are updated once before each release, for everything that is new or looks different since the last one, not in every pull request:

- [README.md](README.md) and the website, [docs/index.html](docs/index.html). Only describe what is in the app.
- The pictures they share. `npm run pictures` makes them all again from the app's interface with example packs, and `npm run pictures updates` makes one. It uses Microsoft Edge. To use another Chromium browser, put its path in `BROWSER_PATH`. [The script](scripts/pictures/pictures.mjs) also says how to add a picture.

The website stays short, so a new feature doesn't get a section of its own:

- Add it as one line of at most six words under **And all of this**, in the group where it fits. A group has at most seven lines. If it's full, join two lines or drop the least useful one.
- The sections with a large picture are for the few things people choose Packyard for: updates, crashes, what a mod brings along, sharing with friends, and signing in. There are never more than five, and three small pictures below them. To add one, take another out, and ask first.
- The details go in the README. A small feature is a line under **Everything else** there too.

To see the website, run `npx vite docs`.

What you add is shared under the project's licence, the [GPL 3.0](LICENSE). Don't add game files, or mods and pictures that you may not share.
