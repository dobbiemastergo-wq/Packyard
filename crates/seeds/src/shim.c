// What Packyard asks of Cubiomes, so that Rust doesn't have to know its structs.
#include "finders.h"
#include "biomes.h"
#include "util.h"
#include "features/end_city.h"
#include "loot/items.h"
#include "loot/loot_table_context.h"
#include "loot/loot_tables/chests/desert_pyramid_1_20.h"
#include "loot/loot_tables/chests/desert_pyramid_1_21_6.h"
#include "loot/loot_tables/chests/desert_pyramid_1_21_9.h"
#include "loot/loot_tables/chests/desert_pyramid_1_21_11.h"

#include <stdlib.h>
#include <string.h>

#ifndef MIN
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#endif

typedef struct {
    Generator g;
    SurfaceNoise sn;
    int dim;
    // Only made when something has to know how high the land is.
    TerrainNoise *land;
} World;

int py_version(const char *name) { return str2mc(name); }

const char *py_biome_name(int mc, int id) { return biome2str(mc, id); }

int py_biome_generates(int mc, int dim, int id)
{
    if (!biomeExists(mc, id) || getDimension(id) != dim)
        return 0;
    return dim != DIM_OVERWORLD || isOverworld(mc, id);
}

int py_structure_type(const char *name)
{
    static const struct { const char *name; int type; } all[] = {
        {"village", Village}, {"outpost", Outpost}, {"mansion", Mansion}, {"camp", Abandoned_Camp},
        {"desert", Desert_Pyramid}, {"jungle", Jungle_Pyramid}, {"igloo", Igloo}, {"hut", Swamp_Hut},
        {"portal", Ruined_Portal}, {"mineshaft", Mineshaft}, {"city", Ancient_City},
        {"trial", Trial_Chambers}, {"trail", Trail_Ruins}, {"treasure", Treasure},
        {"monument", Monument}, {"oceanruin", Ocean_Ruin}, {"shipwreck", Shipwreck},
        {"well", Desert_Well}, {"geode", Geode}, {"fortress", Fortress}, {"bastion", Bastion},
        {"fossil", Nether_Fossil}, {"netherportal", Ruined_Portal_N}, {"endcity", End_City},
        {"gateway", End_Gateway}, {"stronghold", Stronghold},
    };
    for (size_t i = 0; i < sizeof(all) / sizeof(*all); i++)
        if (!strcmp(all[i].name, name))
            return all[i].type;
    return -1;
}

World *py_open(int mc, int large, uint64_t seed, int dim)
{
    World *w = calloc(1, sizeof(World));
    if (!w)
        return NULL;
    w->dim = dim;
    setupGenerator(&w->g, mc, large ? LARGE_BIOMES : 0);
    applySeed(&w->g, dim, seed);
    if (dim == DIM_END)
        initSurfaceNoise(&w->sn, DIM_END, seed, mc);
    return w;
}

void py_close(World *w)
{
    if (w)
        free(w->land);
    free(w);
}

// The height is in blocks for a scale of 1, and in steps of 4 blocks for others.
int py_biomes(const World *w, int scale, int x, int z, int sx, int sz, int y, uint8_t *out)
{
    Range r = {scale, x, z, sx, sz, y, 1};
    int *ids = allocCache(&w->g, r);
    if (!ids)
        return 1;
    int failed = genBiomes(&w->g, ids, r);
    if (!failed)
        for (int i = 0; i < sx * sz; i++)
            out[i] = ids[i] < 0 ? 255 : (uint8_t) ids[i];
    free(ids);
    return failed;
}

static const TerrainNoise *land(World *w)
{
    if (!w->land) {
        w->land = calloc(1, sizeof(TerrainNoise));
        if (w->land) {
            setupTerrainNoise(w->land, w->g.mc, w->g.flags);
            initTerrainNoise(w->land, w->g.seed, w->dim);
        }
    }
    return w->land;
}

// The first block above the land or the sea. Only since 1.18, where the land is
// what decides about some structures.
static int height(World *w, int x, int z)
{
    enum { low = 14, high = 48, count = high - low + 1, sea = 63 };
    double a[count], b[count], c[count], d[count];
    const TerrainNoise *t = land(w);
    if (!t)
        return sea;
    int cx = x >> 2, cz = z >> 2;
    sampleNoiseColumn(t, cx, cz, low, high, a);
    sampleNoiseColumn(t, cx, cz + 1, low, high, b);
    sampleNoiseColumn(t, cx + 1, cz, low, high, c);
    sampleNoiseColumn(t, cx + 1, cz + 1, low, high, d);
    int y = generateColumn(NULL, a, b, c, d, low, high, 8, (x & 3) / 4.0, (z & 3) / 4.0,
        INTERP_1_18, -64, 1);
    return y > sea ? y : sea;
}

static int lowest(World *w, int x, int z, int dx, int dz)
{
    int y = height(w, x, z);
    y = MIN(y, height(w, x, z + dz));
    y = MIN(y, height(w, x + dx, z));
    return MIN(y, height(w, x + dx, z + dz));
}

static int generates(World *w, int type, int x, int z)
{
    Generator *g = &w->g;
    if (type == Nether_Fossil) {
        StructureVariant sv;
        if (!getVariant(&sv, Nether_Fossil, g->mc, g->seed, x, z, -1))
            return 0;
        int bx = g->mc >= MC_1_18 ? (x + sv.x) >> 2 : (x >> 2) + 2;
        int bz = g->mc >= MC_1_18 ? (z + sv.z) >> 2 : (z >> 2) + 2;
        if (getBiomeAt(g, 4, bx, 0, bz) != soul_sand_valley)
            return 0;
        const TerrainNoise *t = land(w);
        BlendedNoise noise;
        if (!t)
            return 0;
        noise = t->base3dNoise;
        return isViableNetherFossilTerrain(x >> 4, z >> 4, &sv, &noise, g->mc);
    }
    if (type == Trail_Ruins && g->mc >= MC_1_18) {
        int bx = x + 0, bz = z + 0;
        int id = getBiomeAt(g, 4, bx >> 2, (height(w, bx, bz) - 15) >> 2, bz >> 2);
        return isViableFeatureBiome(g->mc, type, id);
    }
    if (!isViableStructurePos(type, g, x, z, 0))
        return 0;
    if (type == End_City)
        return isViableEndCityTerrain(g, &w->sn, x, z) != 0;
    if (g->mc < MC_1_18)
        return 1;
    // These need dry land under all their corners.
    if (type == Desert_Pyramid)
        return lowest(w, x, z, 21, 21) > 63;
    if (type == Jungle_Pyramid)
        return lowest(w, x, z, 12, 15) > 63;
    return 1;
}

// Structures that start in this area, as x and z after each other. Gives how many
// there are, and never writes more than `max` of them.
int py_structures(World *w, int type, int x0, int z0, int x1, int z1, int *out, int max)
{
    StructureConfig sc;
    if (!getStructureConfig(type, w->g.mc, &sc) || sc.dim != w->dim)
        return 0;
    int size = sc.regionSize * 16, n = 0;
    for (int rz = floordiv(z0, size); rz <= floordiv(z1 - 1, size); rz++) {
        for (int rx = floordiv(x0, size); rx <= floordiv(x1 - 1, size); rx++) {
            Pos p;
            if (!getStructurePos(type, w->g.mc, w->g.seed, rx, rz, &p))
                continue;
            if (p.x < x0 || p.x >= x1 || p.z < z0 || p.z >= z1 || !generates(w, type, p.x, p.z))
                continue;
            if (n < max) {
                out[2 * n] = p.x;
                out[2 * n + 1] = p.z;
            }
            n++;
        }
    }
    return n;
}

// Whether this End city has a ship, and so an elytra.
int py_end_ship(const World *w, int x, int z)
{
    Piece *pieces = malloc(END_CITY_PIECES_MAX * sizeof(Piece));
    if (!pieces)
        return 0;
    int n = getEndCityPieces(pieces, w->g.seed, x >> 4, z >> 4), found = 0;
    for (int i = 0; i < n && !found; i++)
        found = pieces[i].type == END_SHIP;
    free(pieces);
    return found;
}

// The enchanted golden apples in the four chests of this desert pyramid. Minus one
// for versions whose chests can't be worked out.
int py_desert_apples(const World *w, int x, int z)
{
    int mc = w->g.mc;
    StructureSaltConfig salt;
    if (mc < MC_1_20 || !getStructureSaltConfig(Desert_Pyramid, mc, desert, &salt))
        return -1;
    Piece pyramid = {0};
    if (getStructurePieces(&pyramid, 1, Desert_Pyramid, salt, NULL, mc, w->g.seed, x, z) != 1)
        return -1;
    const LootTableContext *table = mc < MC_1_21_6 ? init_desert_pyramid_1_20()
        : mc < MC_1_21_9 ? init_desert_pyramid_1_21_6()
        : mc < MC_1_21_11 ? init_desert_pyramid_1_21_9()
        : init_desert_pyramid_1_21_11();
    int apples = 0;
    for (int i = 0; i < pyramid.chestCount; i++) {
        LootTableState chest = {0};
        set_loot_prng_type(&chest, JAVA_RANDOM);
        set_loot_seed(&chest, pyramid.lootSeeds[i]);
        generate_loot(table, &chest);
        for (int s = 0; s < chest.generated_item_count; s++)
            if (get_global_item_id(table, chest.generated_items[s].item) == ITEM_ENCHANTED_GOLDEN_APPLE)
                apples += chest.generated_items[s].count;
    }
    return apples;
}

// How far apart these are at most tried, in blocks. Zero if there are none here.
int py_spacing(const World *w, int type)
{
    StructureConfig sc;
    if (type == Stronghold)
        return w->dim == DIM_OVERWORLD && w->g.mc >= MC_1_0 ? 1 : 0;
    if (!getStructureConfig(type, w->g.mc, &sc) || sc.dim != w->dim)
        return 0;
    return sc.regionSize * 16;
}

int py_strongholds(const World *w, int *out, int max)
{
    StrongholdIter sh;
    int n = 0;
    initFirstStronghold(&sh, w->g.mc, w->g.seed);
    while (n < max) {
        int left = nextStronghold(&sh, &w->g);
        out[2 * n] = sh.pos.x;
        out[2 * n + 1] = sh.pos.z;
        n++;
        if (left <= 0)
            break;
    }
    return n;
}

void py_spawn(const World *w, int *out)
{
    Pos p = getSpawn(&w->g);
    out[0] = p.x;
    out[1] = p.z;
}

int py_is_slime_chunk(uint64_t seed, int x, int z) { return isSlimeChunk(seed, x, z); }
