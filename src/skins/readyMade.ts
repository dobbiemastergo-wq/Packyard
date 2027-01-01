// Skins that come with Packyard. They are drawn here, so there is
// nothing to download and no one else's work in them.

import type { Arms } from "./api";
import { astronaut } from "./art/astronaut";
import { farmer } from "./art/farmer";
import { fox } from "./art/fox";
import { knight } from "./art/knight";
import { mage } from "./art/mage";
import { type Art, paint } from "./art/paint";
import { ranger } from "./art/ranger";
import { robot } from "./art/robot";
import { sailor } from "./art/sailor";

export interface ReadyMade {
  name: string;
  art: Art;
}

export const readyMade: ReadyMade[] = [
  { name: "Ranger", art: ranger },
  { name: "Farmer", art: farmer },
  { name: "Night mage", art: mage },
  { name: "Sailor", art: sailor },
  { name: "Knight", art: knight },
  { name: "Astronaut", art: astronaut },
  { name: "Robot", art: robot },
  { name: "Fox hoodie", art: fox },
];

export const draw = ({ art }: ReadyMade, arms: Arms) => paint(art, arms);
