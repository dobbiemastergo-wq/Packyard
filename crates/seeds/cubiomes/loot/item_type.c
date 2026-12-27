// The one function of loot_table_parser.c that the tables use, without the rest.
#include <string.h>

#include "../biomes.h"
#include "items.h"
#include "loot_functions.h"
#include "loot_table_context.h"
#include "loot_table_parser.h"

ItemType get_item_type(const char* item_name)
{
    if (strstr(item_name, "_spear") != NULL) return SPEAR;
    if (strstr(item_name, "_pickaxe") != NULL) return PICKAXE;
    if (strstr(item_name, "_axe") != NULL) return AXE;
    if (strstr(item_name, "_shovel") != NULL) return SHOVEL;
    if (strstr(item_name, "_hoe") != NULL) return HOE;
    if (strstr(item_name, "_sword") != NULL) return SWORD;
    if (strstr(item_name, "_helmet") != NULL) return HELMET;
    if (strstr(item_name, "_chestplate") != NULL) return CHESTPLATE;
    if (strstr(item_name, "_leggings") != NULL) return LEGGINGS;
    if (strstr(item_name, "_boots") != NULL) return BOOTS;

    if (strcmp(item_name, "minecraft:fishing_rod") == 0) return FISHING_ROD;
    if (strcmp(item_name, "minecraft:crossbow") == 0) return CROSSBOW;
    if (strcmp(item_name, "minecraft:trident") == 0) return TRIDENT;
    if (strcmp(item_name, "minecraft:bow") == 0) return BOW;
    if (strcmp(item_name, "minecraft:book") == 0) return BOOK;
    if (strcmp(item_name, "minecraft:mace") == 0) return MACE;

    return NO_ITEM;
}
