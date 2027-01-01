import { useState } from "react";
import { Dialog } from "../ui";
import type * as api from "./api";
import { pictureAddress } from "./pictures";

/** The gallery that the author made. */
export function Gallery({ pictures }: { pictures: api.Picture[] }) {
  const [open, setOpen] = useState<api.Picture | null>(null);
  return (
    <>
      <div className="gallery">
        {pictures.map((picture, i) => (
          <button key={picture.url} onClick={() => setOpen(picture)}>
            <img
              src={pictureAddress(picture.url) ?? undefined}
              alt={picture.title ?? `Picture ${i + 1}`}
              loading="lazy"
            />
            {picture.title && <span>{picture.title}</span>}
          </button>
        ))}
      </div>
      {open && (
        <Dialog title={open.title ?? "Picture"} onClose={() => setOpen(null)}>
          <img
            className="large-picture"
            src={pictureAddress(open.raw_url ?? open.url) ?? undefined}
            alt=""
          />
          {open.description && <p>{open.description}</p>}
          <div className="buttons">
            <button onClick={() => setOpen(null)}>Close</button>
          </div>
        </Dialog>
      )}
    </>
  );
}
