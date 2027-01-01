import type { Art } from "./paint";

/** A plumed steel helmet, plate armour and a red tabard with a golden sun. */
export const knight: Art = {
  materials: {
    lip: { colour: "#a8584a", grain: 0, lean: 2 },
    skin: { colour: "#e3ac84", grain: 0.08, lean: 2 },
    brow: { colour: "#5a3a26", grain: 0.2 },
    eye: { colour: "#35618c", grain: 0 },
    white: { colour: "#f2ede4", grain: 0 },
    steel: { colour: "#a9b4c2", grain: 0.5 },
    mail: { colour: "#6d7684", grain: 1.4 },
    red: { colour: "#b23a3a", grain: 0.7 },
    gold: { colour: "#e6b443", grain: 0.2, lean: 3 },
    leather: { colour: "#5e4030" },
  },
  inks: {
    s: ["skin"], d: ["skin", -0.8], m: ["lip"],
    j: ["brow"], e: ["eye"], w: ["white"],
    a: ["steel"], A: ["steel", 1.2], v: ["steel", -1], V: ["steel", -2.2],
    c: ["mail"], C: ["mail", 0.8], k: ["mail", -1.2],
    r: ["red"], R: ["red", 0.9], q: ["red", -1.1],
    g: ["gold"], G: ["gold", 1.4], o: ["gold", -1],
    l: ["leather"], L: ["leather", 1], n: ["leather", -1],
  },
  head: {
    front: "kkkkkkkk kkkkkkkk kssssssk sjjssjjs swessews kssddssk kssmmssk kkssddkk",
    side: "kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkks kkkkkkss kkkkkkss kkkkkkss kkkkkkkk",
    back: "kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk",
    top: "kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk",
    bottom: "kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk ssssssss ssssssss",
  },
  body: {
    front: "aarrrraa AarrrraA arrGGrra crgGGgrc crrggrrc crrrrrrc llllGlll crrrrrrc crrqqrrc crrqqrrc crqccqrc kqqcckqk",
    side: "aaaa AAaa aaaa cccc cccc cccc llll cccc cccc cccc cccc kkkk",
    back: "aarrrraa AarrrraA arrrrrra crrggrrc crgrrgrc crrggrrc llllllll crrrrrrc crrqqrrc crrqqrrc crqccqrc kqqcckqk",
    top: "AarrrraA aarrrraa aarrrraa AarrrraA",
    bottom: "kkkkkkkk kkkkkkkk kkkkkkkk kkkkkkkk",
  },
  arm: {
    front: "AAaa Aaav vvvv cCcC CcCc cCcC AAAa aaaa vvvv aaav vvav VvVv",
    side: "AAAa AAaa vvvv CcCc cCcC CcCc AAAA aGaa vvvv aaaa avav vVvV",
    back: "Aaaa aaav vvvv cCcC CcCc cCcC AAAa aaaa vvvv aaaa vvvv VVVV",
    top: "aAAa AAAa aAAa aaaa",
    bottom: "VVVV VvVv VvVv VVVV",
  },
  leg: {
    front: "cCcC CcCc cCcC CcCc AAAa aGAa vvvv Aaav Aaav vvvv AAaa VVVV",
    side: "cccc CcCc cCcC CcCc AAAA aaaa vvvv aaaa aaaa vvvv aaaa VVVV",
    back: "cCcC CcCc cCcC CcCc kkkk cCcC aaaa aaaa aaaa vvvv aaaa VVVV",
    top: "cccc cccc cccc cccc",
    bottom: "VVVV VvvV VvvV VVVV",
  },
  over: {
    head: {
      front: "aAArrAAa AAAggAAA aaaggaaa vvvvvvvv a......a a......a av....va aav..vaa",
      side: "aAAAAAAa AAAaaaaa aaaaaaaa aaaaavvv aaaaav.. aagaav.. vaaaaav. vvaaaaav",
      back: "aAArrAAa AAArrAAA aaarraaa aaaqqaaa aaaaaaaa vvvvvvvv aaaaaaaa vvvvvvvv",
      top: "aaarraaa aAArrAAa aAArrAAa aAArrAAa aAArrAAa aAArrAAa aAArrAAa aaarraaa",
    },
    arm: {
      front: "AAAa aaaa vvvv .... .... .... .... .... .... .... .... ....",
      side: "AAAA Agaa aaaa vvvv .... .... .... .... .... .... .... ....",
      back: "Aaaa aaaa vvvv .... .... .... .... .... .... .... .... ....",
      top: "AAAA AAAA aAAa aaaa",
    },
    leg: {
      front: ".... .... .... .... .AA. AaaA .vv. .... .... .... AAAa vvvv",
      side: ".... .... .... .... .... .... .... .... .... .... AAaa vvvv",
      back: ".... .... .... .... .... .... .... .... .... .... aaaa vvvv",
    },
  },
};
