import type { Art } from "./paint";

/** Silver hair, glowing eyes and a midnight robe sewn with stars. */
export const mage: Art = {
  materials: {
    lip: { colour: "#b4606e", grain: 0, lean: 2 },
    skin: { colour: "#eab99a", grain: 0.08, lean: 2 },
    silver: { colour: "#c9cbe6", grain: 0.7 },
    glow: { colour: "#5ff0e8", grain: 0 },
    white: { colour: "#ffffff", grain: 0 },
    robe: { colour: "#4a3690" },
    night: { colour: "#241d4a" },
    gold: { colour: "#eab93f", grain: 0.3, lean: 3 },
    sash: { colour: "#2f8f9a", grain: 0.5 },
    boot: { colour: "#3a2438" },
  },
  inks: {
    s: ["skin"], S: ["skin", 0.6], d: ["skin", -0.8], D: ["skin", -1.5], m: ["lip"],
    h: ["silver"], H: ["silver", 1], j: ["silver", -1], J: ["silver", -2],
    e: ["glow"], E: ["glow", 1.5], w: ["white"],
    r: ["robe"], R: ["robe", 1], v: ["robe", -1], V: ["robe", -2],
    n: ["night"], N: ["night", 1], z: ["night", -1],
    g: ["gold"], G: ["gold", 1.5], o: ["gold", -1],
    t: ["sash"], T: ["sash", 1], u: ["sash", -1],
    b: ["boot"], B: ["boot", 1],
  },
  head: {
    front: "jjjjjjjj jhHHhhhj hhsssjhh hjjssjjh seEsSEes jdsSdsdj jjdmmdjj jjjddjjj",
    side: "jjjjjjjj jhhhHHhj jhhhhhhh jhhhhhhh jhhhhhhs jhhhhhss JjhhhjsS Jjjhjjds",
    back: "jjjjjjjj jhHhhHhj hhHhhHhh hhhhhhhh hjhhhhjh hjhhhhjh jjhjjhjj JjjJJjjJ",
    top: "jhhhhhhj hhHHHhhh hHHhhhhh hhhhhHhh hhhhHhhh hhhHhhhh hhHhhhhh jhhhhhhj",
    bottom: "jjjjjjjj jjjjjjjj jjjjjjjj jjjjjjjj dddddddd dddddddd ssssssss ssssssss",
  },
  body: {
    front: "vrgnngrv rrgnngrr rrrgGrrr rrrgrrrr rGrrrrrr rrrrrrGr tttttttt uuugGuuu rrrgtrrr vrrgtTrr vrrgtrrv VrrgurVv",
    side: "rrrr rrrr rrrr vrrv rrGr rrrr tttt uuuu rrrr vrrv vrrv VrrV",
    back: "vrrrrrrv rrrrrrrr rrrGrrrr rrrrrrrr rrrrrrGr rGrrrrrr tttttttt uuuuuuuu rrrrrrrr vrrvrrrv vrrvrrrv VrrVrrVv",
    top: "vrrrrrrv rrrrrrrr rrrrrrrr vrrrrrrv",
    bottom: "zzzzzzzz zzzzzzzz zzzzzzzz zzzzzzzz",
  },
  arm: {
    front: "RRrr rrrr rrrv rrrr rrrr vrrr rrrv gGgg nnnn zzzz Ssss dsds",
    side: "RRRr rrrr rrGr rrrr rrrr rrrr Grrr gggG nnnn zzzz ssss dsds",
    back: "RRrr rrrr vrrr rrrr rrrr rrrv vrrr gggg nnnn zzzz ssss dddd",
    top: "rRRr RRRr rRRr rrrr",
    bottom: "dddd dsds dsds dddd",
  },
  leg: {
    front: "rrrv rRrv rrrv rrRv vrrv rrrr rRrv vrrv oooo bBbb bBBb zzzz",
    side: "vrrr vrRr vrrr vrrr vvrr vrGr vrrr vvrr oooo bbbb bbbB zzzz",
    back: "vrrv vrrv vrrv vrrv vvvv vrrv vrrv vrrv oooo bbbb bbbb zzzz",
    top: "rrrr rrrr rrrr rrrr",
    bottom: "zzzz zbbz zbbz zzzz",
  },
  over: {
    head: {
      front: "nNNNNNNn ng.gg.gn n......n ........ ........ ........ ........ ........",
      side: "nNNNNNNn nnnnnGgn zngnnnn. znnnnn.. znnnn... znnnn... zznnn... .zzn....",
      back: "nNNNNNNn nnnnnnnn nnnnngnn nngnnnnn znnnnnnz znnnGnnz zznnnnzz .zzzzzz.",
      top: "nnnnnnnn nNNNNNNn nNNgNNNn nNNNNNNn nNNNNgNn nNgNNNNn nNNNNNNn nnggggnn",
    },
    body: {
      front: "gn....ng og....go .o....o. ........ ........ ........ ........ ...gg... ...T.... ...t.... ...t.... ........",
      side: "nnnn o..o .... .... .... .... .... .... .... .... .... oooo",
      back: "gnnnnnng nnnnnnnn nnnggnnn znggggnz .nngGnn. .znggnz. ..nnnn.. ...zz... ........ ........ ........ oooooooo",
      top: "nnnnnnnn nn....nn n......n ........",
    },
    arm: {
      front: "nNNn onno .... .... .... vrrv rrrr gGgg .... .... .... ....",
      side: "nNNn nnnn o..o .... .... rrrr rrrr gggG .... .... .... ....",
      back: "nNNn nnnn o..o .... .... vrrv rrrr gggg .... .... .... ....",
      top: "nNNn NNNn nNNn nnnn",
    },
    leg: {
      front: ".... .... .... .... .... .... .... .... .... .... .... ....",
      side: ".... .... .... .... .... .... .... .... .... .... .... ....",
    },
  },
};
