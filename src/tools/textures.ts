import { dataUrl } from "./dataUrl";

export type Textures = {
  /** The picture of each block that the installed game has one for. */
  urls: Record<string, string>;
  /** The colour that each of those looks on the whole. */
  looks: Record<string, string>;
};

/** The colour of the first 16 by 16 of a picture: moving ones are a strip of them. */
function average(url: string): Promise<string | undefined> {
  return new Promise((resolve) => {
    const image = new Image();
    image.onerror = () => resolve(undefined);
    image.onload = () => {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 16;
      const context = canvas.getContext("2d")!;
      context.drawImage(image, 0, 0, image.width, image.width, 0, 0, 16, 16);
      const data = context.getImageData(0, 0, 16, 16).data;
      const sum = [0, 0, 0];
      let count = 0;
      for (let at = 0; at < data.length; at += 4) {
        if (data[at + 3] < 128) continue;
        for (let c = 0; c < 3; c++) sum[c] += data[at + c];
        count++;
      }
      resolve(count ? "#" + sum.map((part) => Math.round(part / count).toString(16).padStart(2, "0")).join("") : undefined);
    };
    image.src = url;
  });
}

export async function loadTextures(found: Record<string, number[]>): Promise<Textures> {
  const all: Textures = { urls: {}, looks: {} };
  await Promise.all(
    Object.entries(found).map(async ([block, bytes]) => {
      const url = await dataUrl(new Blob([new Uint8Array(bytes)], { type: "image/png" }));
      const look = await average(url);
      if (!look) return;
      all.urls[block] = url;
      all.looks[block] = look;
    }),
  );
  return all;
}
