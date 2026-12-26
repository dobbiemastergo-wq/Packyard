import { SIZE } from "./layout";
import { complete, type Pixels } from "./pixels";
import type { Skin } from "./api";

async function read(file: Blob) {
  // Without these options, browsers may adjust the colours.
  const image = await createImageBitmap(file, {
    colorSpaceConversion: "none",
    premultiplyAlpha: "none",
  }).catch(() => {
    throw new Error("That file isn't an image");
  });
  const { width, height } = image;
  // Reading a huge picture only to refuse it would be slow.
  if (width > SIZE || height > SIZE) return { data: new Uint8ClampedArray(), width, height };
  const context = new OffscreenCanvas(width, height).getContext("2d")!;
  context.drawImage(image, 0, 0);
  return { data: context.getImageData(0, 0, width, height).data, width, height };
}

/** Reads a skin file and works out which arms it was drawn for. */
export async function importImage(file: Blob) {
  const { data, width, height } = await read(file);
  return complete(data, width, height);
}

export async function decode(skin: Pick<Skin, "png" | "arms">): Promise<Pixels> {
  const bytes = Uint8Array.from(atob(skin.png), (c) => c.charCodeAt(0));
  const { data, width, height } = await read(new Blob([bytes], { type: "image/png" }));
  return complete(data, width, height, skin.arms).pixels;
}

export function encode(pixels: Pixels): string {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = SIZE;
  canvas.getContext("2d")!.putImageData(new ImageData(pixels, SIZE, SIZE), 0, 0);
  return canvas.toDataURL("image/png").split(",")[1];
}
