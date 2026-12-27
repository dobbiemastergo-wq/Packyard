# Cubiomes

A copy of the parts that Packyard uses of [Cubiomes](https://github.com/xpple/cubiomes), at commit
`f91cf70e6eac8d3202e2e3a555494e6dadc91cd7`. It works like Minecraft's own world generation. Its licence is in
[LICENSE](LICENSE).

Left out: loot other than what desert pyramids hold (`loot/`, with its own licence; `item_type.c` is cut out of its parser), ores, caves, villages before 1.14, and searching for seeds.

Changed, because Microsoft's compiler has no arrays of a variable length:

- `finders.c`: `isViableEndCityTerrain`, `isViableNetherFossilTerrain` and the list of shipwrecks
- `terrainnoise.c`: `generateRegion`
- `features/abandoned_camp.c`: `campCount`
- `loot/loot_table_context.c`: two such arrays, and in the tables of `loot/loot_tables` the empty arrays and the pools, which are written inside the list of pools

To take over a newer version, copy the same files and make these changes again. Then run the tests, which
compare with worlds that Minecraft itself made.
