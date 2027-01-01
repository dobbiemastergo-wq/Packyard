import type { Art } from "./paint";

/** A forest scout: a deep hood and cape, a laced jerkin, a quiver strap and tall boots. */
export const ranger: Art = {
  materials: {
    lip: { colour: "#a8584a", grain: 0, lean: 2 },
    skin: { colour: "#d89a72", grain: 0.08, lean: 2 },
    hair: { colour: "#6a3f24", grain: 0.9, lean: 3 },
    eye: { colour: "#4f8a4a", grain: 0 },
    white: { colour: "#f2ede4", grain: 0 },
    cloak: { colour: "#3d6b45" },
    shirt: { colour: "#c9b58a" },
    leather: { colour: "#7a4a2b" },
    dark: { colour: "#3b2a22" },
    brass: { colour: "#d6a83c", grain: 0.2, lean: 3 },
    trouser: { colour: "#5d5140" },
    feather: { colour: "#c4452f", grain: 0.3 },
  },
  inks: {
    s: ["skin"], S: ["skin", 0.7], d: ["skin", -0.8], D: ["skin", -1.6], m: ["lip"],
    h: ["hair"], H: ["hair", 1], j: ["hair", -1],
    e: ["eye"], w: ["white"],
    c: ["cloak"], C: ["cloak", 0.9], v: ["cloak", -1], V: ["cloak", -2],
    t: ["shirt"], T: ["shirt", 0.8], u: ["shirt", -1],
    l: ["leather"], L: ["leather", 1], k: ["leather", -1],
    b: ["dark"], B: ["dark", 1], n: ["dark", -1],
    g: ["brass"], G: ["brass", 1.2],
    p: ["trouser"], P: ["trouser", 0.8], q: ["trouser", -1],
    r: ["feather"], R: ["feather", 1],
  },
  head: {
    front: "jjjjjjjj jhHhhHhj hhhhhHhh sjjssjjh swessews sdsSdsds dssmmssd ddssssdd",
    side: "jjjjjjjj hhHhhhhj jhhhHhhh jhhhhhhs jhhhhdSs jjhhhdss jjjhssss jjjdddsd",
    back: "jjjjjjjj hhhhHhhh hHhhhhHh hhhhhhhh hhhHhhhh jhhhhhhj jjhhhhjj dddddddd",
    top: "jhhhhhhj hhHhhhhh hhhHhhhh hhhhHHhh hhhHhhhh hHhhhhhh hhhhhHhh jhhhhhhj",
    bottom: "dddddddd dddddddd dddddddd dddddddd dddddddd dddddddd ssssssss ssssssss",
  },
  body: {
    front: "tuTssTut vttDDttv vLltttlk vlLluTlk lllltlkl vllllLkv klllllkk llLlllll bbbgGbbb vcllklcv vcclklcv vvcqqcvv",
    side: "cccc vccv llll llll llll llll llll llll bBbb cccc cccc vvvv",
    back: "vccccccv cccccccc ccccccCc cccccccc cccccccc cccccccc cccccccc cccccccc bbbbbbbb cccccccc cccccccc vvcccvvv",
    top: "vccccccv vcccccvv vccccccv vccccccv",
    bottom: "qqqqqqqq qqqqqqqq qqqqqqqq qqqqqqqq",
  },
  arm: {
    front: "cCcc cccc cccv vccv tttt tttu klLk lLll klLk llll Ssss dsds",
    side: "cCCc cccc cccc vccv tttt tttt kkkk llll glll llll ssSs dsds",
    back: "cccc cccc cccv vccv tttt uttt klll llll klll llll ssss dddd",
    top: "cCCc CCCc cCCc cccc",
    bottom: "dddd dsds dsds dddd",
  },
  leg: {
    front: "pPpq pPPq pPpq ppPq qPpq LLLL klLl llkl llll klll bbbb nnnn",
    side: "qppp qpPp qppp qppp qqpp LLLL llll llgl llll llll bbbb nnnn",
    back: "qppq qppq qppq qppq qqqq kkkk llll llll llll llll bbbb nnnn",
    top: "pppp pppp pppp pppp",
    bottom: "nnnn nbbn nbbn nnnn",
  },
  over: {
    head: {
      front: "cCCCCCCc cv....vc c......c v......v v......v v......v vv....vv .vv..vv.",
      side: "cCCCCCCc ccccCCCc vccccccv vcccccv. vccccv.. vcccccv. vvccccvv .vvccccv",
      back: "cCCCCCCc ccCccccc cccvcccc ccccvccc cccvcccc ccccvccc vcccvccv vvccvcvv",
      top: "cccccccc cCCvCCCc cCCvCCCc cCCvCCCc cCCvCCCc ccCvCCcc ccccccCc vccccccv",
    },
    body: {
      front: "cv....vc cg....vc c.k..... ..k..... ...k.... ....k... .....k.. ......k. ......l. ........ ........ ........",
      side: "cccc cc.. c... .... .... .... .... .... .... .... .... ....",
      back: "cRcrcTcc cRcrcTCc cltltlcc cgLLLgCc clllllvc cllLllvc clllllvc clLlllvc cgLLLgvc clllllvc cvllllvc v.vv.vv.",
      top: "cccccccc cccccccc c......c ........",
    },
    arm: {
      front: "cCcc cccc vcv. .... .... .... .... .... LLLL .... .... ....",
      side: "cCCc cccc cccc v.v. .... .... .... .... LLLL .... .... ....",
      back: "cccc cccc cccv vv.. .... .... .... .... LLLL .... .... ....",
      top: "cCCc cCCc cccc cccc",
    },
    leg: {
      front: ".... .... .... .... .... LLlL .... .... .... .... .... ....",
      side: ".... .... .... .... .... LLLL .... ..g. .... .... .... ....",
      back: ".... .... .... .... .... llll .... .... .... .... .... ....",
    },
  },
};
