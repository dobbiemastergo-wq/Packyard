import type { Art } from "./paint";

/** Ginger hair and freckles, a white cap, a striped shirt and a red neckerchief. */
export const sailor: Art = {
  materials: {
    lip: { colour: "#a94f45", grain: 0, lean: 2 },
    skin: { colour: "#f0bd97", grain: 0.08, lean: 2 },
    hair: { colour: "#c8632a", grain: 0.8, lean: 3 },
    eye: { colour: "#2f77a6", grain: 0 },
    white: { colour: "#eef0ee", grain: 0.35 },
    navy: { colour: "#2f4775" },
    red: { colour: "#c63f3a", grain: 0.4 },
    gold: { colour: "#e0ad42", grain: 0.2, lean: 3 },
    shoe: { colour: "#28252c", grain: 0.5 },
    ink: { colour: "#4d7f88", grain: 0 },
  },
  inks: {
    s: ["skin"], S: ["skin", 0.6], d: ["skin", -0.8], D: ["skin", -1.5], m: ["lip"], f: ["skin", -1.2],
    k: ["skin", 0.4],
    h: ["hair"], H: ["hair", 1], j: ["hair", -1], J: ["hair", -2],
    e: ["eye"], w: ["white", 0.3], a: ["white", -1],
    W: ["white"], A: ["white", -1.4],
    n: ["navy"], N: ["navy", 0.9], v: ["navy", -1], V: ["navy", -2],
    r: ["red"], R: ["red", 1], q: ["red", -1],
    g: ["gold"],
    b: ["shoe"], B: ["shoe", 1.2],
    t: ["ink"],
  },
  head: {
    front: "jhhhhhhj hHHhhhhh hhssssjh sjjssjjs swessews sfsSdsfs dsmwwmsd ddssssdd",
    side: "jhhhhhhj hhhhHHhh jhhhhhhh jhhhhhhh jhhhhjds jjhhhdss jjjhhsss jjddddsd",
    back: "jhhhhhhj hhHhhHhh hHhhhhhh hhhhhHhh jhhHhhhj jjhhhhjj djjjjjjd ddddddds",
    top: "hhhhhhhh hhHhhhhh hhhhhHhh hhhhhhhh hHhhhhhh hhhhhhhh hhhhHhhh hhhhhhhh",
    bottom: "dddddddd dddddddd dddddddd dddddddd ssssssss ssssssss ssssssss ssssssss",
  },
  body: {
    front: "WWDssDWW nnnDDnnn WWWWWWWW nnnnnnnn WWWWWWWW nnnnnnnn WWWWWWWW nnnnnnnn vvvggvvv nnnnvnnn nnnvvnnn nnvvvvnn",
    side: "WWWW nnnn WWWW nnnn WWWW nnnn WWWW nnnn vvvv nnnn nnnn nnnn",
    back: "WWWWWWWW nnnnnnnn WWWWWWWW nnnnnnnn WWWWWWWW nnnnnnnn WWWWWWWW nnnnnnnn vvvvvvvv nnnnvnnn nNNnvNNn nnnvvnnn",
    top: "WWWWWWWW WWWWWWWW WWWWWWWW WWWWWWWW",
    bottom: "vvvvvvvv vvvvvvvv vvvvvvvv vvvvvvvv",
  },
  arm: {
    front: "WWWW nnnn WWWW nnnn WWWW Ssss ssSs Ssss ssss ssss kkkk dsds",
    side: "WWWW nnnn WWWW nnnn WWWW SSss sttS stts ttts ssts Ssss dsds",
    back: "WWWW nnnn WWWW nnnn WWWW ssss ssss ssss ssss ssss ssss dddd",
    top: "WWWW WWWW WWWW WWWW",
    bottom: "dddd dsds dsds dddd",
  },
  leg: {
    front: "nNnv nNNv nNnv nnNv vNnv nNnv nNnv nNnv NnnN nnnv bBBb bbbb",
    side: "vnnn vnNn vnnn vnnn vvnn vnNn vnnn vnnn vnnn vnnn bbbB bbbb",
    back: "vnnv vnnv vnnv vnnv vvvv vnnv vnnv vnnv vnnv vnnv bbbb bbbb",
    top: "nnnn nnnn nnnn nnnn",
    bottom: "bbbb bBBb bBBb bbbb",
  },
  over: {
    head: {
      front: "aWWWWWWa nnnggnnn ........ ........ ........ ........ ........ ........",
      side: "aWWWWWWa nnnnnnnn ........ ........ ........ ........ ........ ........",
      back: "aWWWWWWa nnnnnnnn ...nn... ...nn... ..n..n.. ........ ........ ........",
      top: "aaaaaaaa aWWWWWWa aWWWWWWa aWWrrWWa aWWrrWWa aWWWWWWa aWWWWWWa aaaaaaaa",
    },
    body: {
      front: "rR....Rr qrR..Rrq ..qrRrq. ...Rr... ...rq... ...r.q.. ........ ........ vvvggvvv ........ ........ ........",
      side: ".... .... .... .... .... .... .... .... vvvv .... .... ....",
      back: "rRRRRRRr qrrrrrrq .qrrrrq. ..qrrq.. ...qq... ........ ........ ........ vvvvvvvv ........ ........ ........",
      top: "rrrrrrrr r......r r......r ........",
    },
    arm: {
      front: ".... .... .... .... aaaa .... .... .... .... .... .... ....",
      side: ".... .... .... .... aaaa .... .... .... .... .... .... ....",
      back: ".... .... .... .... aaaa .... .... .... .... .... .... ....",
    },
    leg: {
      front: ".... .... .... .... .... .... .... .... NNNN vnnv .... ....",
      side: ".... .... .... .... .... .... .... .... NNNN vnnn .... ....",
      back: ".... .... .... .... .... .... .... .... nnnn vnnv .... ....",
    },
  },
};
