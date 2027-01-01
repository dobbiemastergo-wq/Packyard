import type { Art } from "./paint";

/** A cosy fox hoodie with ears, over shorts, striped socks and trainers. */
export const fox: Art = {
  materials: {
    lip: { colour: "#c85a62", grain: 0, lean: 2 },
    skin: { colour: "#f2c3a0", grain: 0.08, lean: 2 },
    hair: { colour: "#4a3040", grain: 0.7, lean: 4 },
    eye: { colour: "#8a5a2a", grain: 0, lean: 3 },
    white: { colour: "#ffffff", grain: 0 },
    blush: { colour: "#ee9088", grain: 0, lean: 2 },
    fox: { colour: "#e87a2c", grain: 0.5, lean: 4 },
    cream: { colour: "#f6ead6", grain: 0.5 },
    ear: { colour: "#46283a", grain: 0.3 },
    jeans: { colour: "#4b587e" },
    sock: { colour: "#efe6da", grain: 0.4 },
    shoe: { colour: "#c9454b", grain: 0.4 },
  },
  inks: {
    s: ["skin"], S: ["skin", 0.5], d: ["skin", -0.8], m: ["lip"], x: ["blush"],
    h: ["hair"], H: ["hair", 1], j: ["hair", -1],
    e: ["eye"], E: ["eye", -1.5], w: ["white"],
    f: ["fox"], F: ["fox", 0.9], v: ["fox", -1], V: ["fox", -2],
    c: ["cream"], C: ["cream", 0.7], u: ["cream", -1],
    k: ["ear"], K: ["ear", 1],
    n: ["jeans"], N: ["jeans", 0.9], q: ["jeans", -1],
    o: ["sock"], r: ["shoe"], R: ["shoe", 1], z: ["shoe", -1.2],
  },
  head: {
    front: "jjjjjjjj jhHHhhhj hhhhhhsh hjsssjjh sEwssEws sxesSexs dssmmssd ddssssdd",
    side: "jjjjjjjj jhhHHhhj jhhhhhhh jhhhhhhh jhhhhhhs jhhhhhss jjhhhjss jjjhjdds",
    back: "jjjjjjjj jhhHHhhj hhhhhhhh hhhhhhhh hhhhhhhh jhhhhhhj jhhhhhhj jjhjjhjj",
    top: "hhhhhhhh hhhhhhhh hhhhhhhh hhhhhhhh hhhhhhhh hhhhhhhh hhhhhhhh hhhhhhhh",
    bottom: "jjjjjjjj jjjjjjjj jjjjjjjj jjjjjjjj dddddddd dddddddd ssssssss ssssssss",
  },
  body: {
    front: "ffvccvff ffffffff ffffffff ffffffff ffffffff ffvvvvff fvffffvf fvffffvf vvvvvvvv nnnqqnnn nnnqqnnn nnqqqqnn",
    side: "ffff ffff ffff ffff ffff ffff ffff ffff vvvv nnnn nnnn nnnn",
    back: "ffffffff ffffffff ffffffff ffffffff ffffffff ffffffff ffffffff ffffffff vvvvvvvv nnnnqnnn nNNnqNNn nnnqqnnn",
    top: "ffffffff ffffffff ffffffff ffffffff",
    bottom: "qqqqqqqq qqqqqqqq qqqqqqqq qqqqqqqq",
  },
  arm: {
    front: "FFff ffff ffff fffv ffff ffff fffv ffff vvvv kkkk Ssss dsds",
    side: "FFFf ffff ffff ffff ffff ffff ffff ffff vvvv kkkk ssss dsds",
    back: "Ffff ffff ffff ffff ffff ffff ffff ffff vvvv kkkk ssss dddd",
    top: "fFFf FFFf fFFf ffff",
    bottom: "dddd dsds dsds dddd",
  },
  leg: {
    front: "nNnq nNnq nnnq qqqq Ssss Ssss oooo rrrr oooo RRRr rooR oooo",
    side: "nnnn nnnn nnnn qqqq ssss ssss oooo rrrr oooo rrrr orrr oooo",
    back: "nnnq nnnq nnnq qqqq ssss dsss oooo rrrr oooo zrrz rrrr oooo",
    top: "nnnn nnnn nnnn nnnn",
    bottom: "uuuu uzzu uzzu uuuu",
  },
  over: {
    head: {
      front: "kffFFffk ff....ff f......f f......f f......f f......f fc....cf .cc..cc.",
      side: "fFFFFkkf ffffffff vffffffv vfffffv. vffffv.. vfffffv. vvffffcc .vvffccc",
      back: "fFFFFFFf ffffffff fffvffff ffffvfff fffvffff ffffvfff vffvffvv vvffvfvv",
      top: "ffffffff fFFvFFFf fFFvFFFf fFFvFFFf fFFvFFFf kFFffFFk kkFffFkk kkffffkk",
    },
    body: {
      front: "fv....vf ........ ..c..c.. ..c..c.. ..o..o.. ..vvvv.. .v....v. .v....v. vvvvvvvv ........ ........ ........",
      side: "ffff .... .... .... .... .... .... .... vvvv .... .... ....",
      back: "vFFFFFFv vffffffv .vffffv. ..vvvv.. ...VV... ..VFfV.. .VfFFfV. .VffffV. vVcCCcVv ..ucCu.. ...uu... ........",
    },
    arm: {
      front: ".... .... .... .... .... .... .... .... vvvv kkkk .... ....",
      side: ".... .... .... .... .... .... .... .... vvvv kkkk .... ....",
      back: ".... .... .... .... .... .... .... .... vvvv kkkk .... ....",
    },
    leg: {
      front: ".... .... .... qqqq .... .... .... .... .... RRRr rooR oooo",
      side: ".... .... .... qqqq .... .... .... .... .... rrrr orrr oooo",
      back: ".... .... .... qqqq .... .... .... .... .... zrrz rrrr oooo",
    },
  },
};
