import type { Art } from "./paint";

/** A white space suit with a sealed helmet, a golden visor and an air pack. */
export const astronaut: Art = {
  materials: {
    suit: { colour: "#dde2ea", grain: 0.45 },
    trim: { colour: "#e8782f", grain: 0.3, lean: 3 },
    metal: { colour: "#7c8797", grain: 0.4 },
    visor: { colour: "#d99a2b", grain: 0.1, lean: 5 },
    glass: { colour: "#fff1b8", grain: 0 },
    panel: { colour: "#2b3550", grain: 0.2 },
    blue: { colour: "#3f86d6", grain: 0.2 },
    red: { colour: "#d8433c", grain: 0.1 },
    green: { colour: "#53c06a", grain: 0.1 },
  },
  inks: {
    s: ["suit"], S: ["suit", 1], d: ["suit", -0.8], D: ["suit", -1.6],
    o: ["trim"], O: ["trim", -1],
    m: ["metal"], M: ["metal", 1], k: ["metal", -1.2],
    v: ["visor"], V: ["visor", 1.3], u: ["visor", -1.3], U: ["visor", -2.4],
    w: ["glass"],
    p: ["panel"], b: ["blue"], r: ["red"], g: ["green"],
  },
  head: {
    front: "ssssssss sUUUUUUs UuuvvwwU UuvvvvwU UvvVvvvU UvVVvvuU sUuuuuUs ssssssss",
    side: "ssssssss ssssssss sssmmsss ssmkkmss ssmkkmss sssmmsss ssssssss dddddddd",
    back: "ssssssss ssssssss sdddddds sdddddds sdddddds ssssssss ssssssss dddddddd",
    top: "dssssssd ssssssss sSSssSSs sSSssSSs sSSssSSs sSSssSSs ssssssss dssssssd",
    bottom: "dddddddd dddddddd dddddddd dddddddd dddddddd dddddddd dddddddd dddddddd",
  },
  body: {
    front: "mmMMMMmm ssmmmmss osssssso sppppppS spbbrgps spbbppps sppppppS ssssssss mmmooMmm sssddsss ssdssdss sddssdds",
    side: "ssss ssss oooo ssss ssss ssss ssss dddd mmmm ssss ssss dddd",
    back: "mmMMMMmm ssssssss osssssso ssssssss ssssssss ssssssss ssssssss ssssssss mmmmmmmm sssddsss ssdssdss sddssdds",
    top: "smmmmmms smmmmmms smmmmmms smmmmmms",
    bottom: "dddddddd dddddddd dddddddd dddddddd",
  },
  arm: {
    front: "Ssss ssss oooo ssss ssss dddd ssss ssss mmmm kmkk kkkk kkkk",
    side: "SSss sbbs sbrs ssss ssss dddd ssss ssss mmMm kmmk kkkk kkkk",
    back: "ssss ssss oooo ssss ssss dddd ssss ssss mmmm kkkk kkkk kkkk",
    top: "sSSs SSSs sSSs ssss",
    bottom: "kkkk kkkk kkkk kkkk",
  },
  leg: {
    front: "ssss ssss ssss sssd ssss oooo dddd ssss ssss mMMm mmmm kkkk",
    side: "ssss smms smms ssss ssss oooo dddd ssss ssss mmmm mmmm kkkk",
    back: "ssss ssss ssss ssss ssss oooo dddd ssss ssss mmmm mmmm kkkk",
    top: "ssss ssss ssss ssss",
    bottom: "kkkk kmmk kmmk kkkk",
  },
  over: {
    body: {
      back: "........ .mMMMMm. .mMssMm. .msssSm. .msoosm. .mssssm. .msssSm. .msssSm. .mkkkkm. ........ ........ ........",
      front: ".m....m. .m....m. ........ ........ ........ ........ ........ ........ mmmooMmm ........ ........ ........",
    },
    arm: {
      front: ".... .... .... .... .... dddd .... .... mmmm .... .... ....",
      side: ".... .... .... .... .... dddd .... .... mmMm .... .... ....",
      back: ".... .... .... .... .... dddd .... .... mmmm .... .... ....",
    },
    leg: {
      front: ".... .... .... .... .... .... .... .... .... mMMm mmmm kkkk",
      side: ".... .... .... .... .... .... .... .... .... mmmm mmmm kkkk",
      back: ".... .... .... .... .... .... .... .... .... mmmm mmmm kkkk",
    },
  },
};
