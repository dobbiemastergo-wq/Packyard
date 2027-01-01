import type { Art } from "./paint";

/** A friendly copper robot with a screen for a face and a glowing core. */
export const robot: Art = {
  materials: {
    copper: { colour: "#c9764a", grain: 0.45, lean: 5 },
    brass: { colour: "#dcae55", grain: 0.3, lean: 3 },
    iron: { colour: "#5b6473", grain: 0.4 },
    screen: { colour: "#17242e", grain: 0.15 },
    glow: { colour: "#52e6cf", grain: 0 },
    red: { colour: "#e0524a", grain: 0 },
    verdigris: { colour: "#5fae9a", grain: 1 },
  },
  inks: {
    c: ["copper"], C: ["copper", 1.2], v: ["copper", -1], V: ["copper", -2],
    b: ["brass"], B: ["brass", 1.3], o: ["brass", -1],
    i: ["iron"], I: ["iron", 1], k: ["iron", -1.4],
    s: ["screen"], S: ["screen", 1],
    g: ["glow"], G: ["glow", 1.6], q: ["glow", -1.5],
    r: ["red"], p: ["verdigris"],
  },
  head: {
    front: "CCCCCCCc CbbbbbbV CsssssSV CsgGsgGV CsggsggV CsssssSV CsqggqsV vVVVVVVV",
    side: "Cccccccc cccccccv cciiiicv cciIkicv ccikkicv cciiiicv cccccccv vVVVVVVV",
    back: "Cccccccc cvvvvvvc cvkkkkvc cvccccvc cvkkkkvc cvccccvc cvvvvvvc vVVVVVVV",
    top: "cccccccc cCCCCCCc cCbbbbCc cCbiibCc cCbiibCc cCbbbbCc cCCCCCCc cccccccc",
    bottom: "VVVVVVVV VVVVVVVV VVkkkkVV VVkiikVV VVkiikVV VVkkkkVV VVVVVVVV VVVVVVVV",
  },
  body: {
    front: "kiiIIiik CCCCCCcc CbooooBv CoqggqoV CoqGGqoV CoqggqoV CbooooBv cccccccV VVVVVVVV kiIiiIik CcbbbbcV vVVkkVVv",
    side: "kiik Cccc cbbv cccv cccv cccv cbbv cccv VVVV kiik Cccv vVVv",
    back: "kiiIIiik CCCCCCcc Cccccccv Ckkkkkkv Cccccccv Ckkkkkkv Cccccccv cccccccV VVVVVVVV kiIiiIik CccccccV vVVkkVVv",
    top: "ciiiiiic iIkkkkIi iIkkkkIi ciiiiiic",
    bottom: "kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk",
  },
  arm: {
    front: "CCCc Cccv bbbo kiik iIik kiik CCCc Cccv Cccv obbo kIik ikik",
    side: "CCCc Cbbv bbbo kiik iIik kiik CCCc Cccv Cccv obbo kiik ikik",
    back: "Cccc cccv bbbo kiik iIik kiik Cccc cccv cccv obbo kiik ikik",
    top: "cCCc CbbC CbbC cccc",
    bottom: "kkkk kiik kiik kkkk",
  },
  leg: {
    front: "kiIk kiik CCCc Cccv bbbo kiIk iIik CCCc Cccv Cccv bbbo VVVV",
    side: "kiik kiik CCCc Cbcv bbbo kiik iiik CCCc Cccv Cccv bbbo VVVV",
    back: "kiik kiik cccc cccv bbbo kiik iiik Cccc cccv cccv bbbo VVVV",
    top: "kkkk kiik kiik kkkk",
    bottom: "VVVV VkkV VkkV VVVV",
  },
  leftArm: {
    front: "CCCc Cccv bbbo kiik iIik kiik CCpc Cppv Cccv obbo kIik ikik",
    side: "CCCc Cbbv bbbo kiik iIik kiik CCCc pccv ppcv obbo kiik ikik",
    back: "Cccc cccv bbbo kiik iIik kiik Cccc cccv cccv obbo kiik ikik",
    top: "cCCc CbbC CbbC cccc",
    bottom: "kkkk kiik kiik kkkk",
  },
  over: {
    head: {
      front: "........ ........ ........ ........ ........ ........ ........ ........",
      side: "........ ........ ........ ..bBBb.. ..bkkb.. ..bbbb.. ........ ........",
      top: "........ ........ ........ ...rr... ...rr... ........ ........ ........",
    },
    body: {
      front: "........ ........ .b....b. ........ ........ ........ .b....b. ........ bbbbbbbb ........ ........ ........",
      back: "........ ........ ..iiii.. ..igGi.. ..iggi.. ..iiii.. ........ ........ bbbbbbbb ........ ........ ........",
      side: ".... .... .... .... .... .... .... .... bbbb .... .... ....",
    },
    arm: {
      front: "CCCc Cccv bbbo .... .... .... .... .... .... .... .... ....",
      side: "CCCc Cccv bbbo .... .... .... .... .... .... .... .... ....",
      back: "Cccc cccv bbbo .... .... .... .... .... .... .... .... ....",
      top: "cCCc CCCc cCCc cccc",
    },
  },
};
