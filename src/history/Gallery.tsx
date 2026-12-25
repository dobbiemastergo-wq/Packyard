import { useState } from "react";
import type { Notice } from "../App";
import { changePicture } from "../settings/pictures";
import { Dialog } from "../ui";
import * as api from "./api";
import { Picture } from "./Picture";
import { when } from "./words";

export interface Shot extends api.Screenshot {
  /** The id of the pack it was taken in. */
  pack: string;
  /** Shown when there are several packs. */
  packName?: string;
}

const key = (shot: Shot) => `${shot.pack} ${shot.name}`;

/** Screenshots to look through, copy and delete. */
export function Gallery(props: {
  shots: Shot[];
  /** How many to show at first, and how many more each time. */
  step: number;
  onDeleted: () => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}) {
  const { shots, step, onNotice, onError } = props;
  const [limit, setLimit] = useState(step);
  const [open, setOpen] = useState<Shot | null>(null);
  const [deleting, setDeleting] = useState(false);

  const at = shots.findIndex((s) => open && key(s) === key(open));
  const title = (shot: Shot) => when(shot.taken) + (shot.packName ? ` in ${shot.packName}` : "");
  const close = () => {
    setOpen(null);
    setDeleting(false);
  };

  async function copy(shot: Shot) {
    try {
      const png = new Blob([await api.readScreenshot(shot.pack, shot.name)], { type: "image/png" });
      await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
      onNotice({ text: "The screenshot was copied" });
    } catch (error) {
      onError(`Couldn't copy the screenshot. ${error}`);
    }
    close();
  }

  async function usePicture(shot: Shot) {
    close();
    try {
      await changePicture(shot.pack, new Blob([await api.readScreenshot(shot.pack, shot.name)]));
      const of = shot.packName ?? "the pack";
      onNotice({ text: `This screenshot is now the picture of ${of}` });
    } catch (error) {
      onError(error);
    }
  }

  async function remove(shot: Shot) {
    close();
    try {
      await api.deleteScreenshot(shot.pack, shot.name);
      onNotice({ text: "The screenshot was moved to the Recycle Bin" });
    } catch (error) {
      onError(error);
    }
    props.onDeleted();
  }

  return (
    <>
      <div className="shots">
        {shots.slice(0, limit).map((shot) => (
          <button
            key={key(shot)}
            aria-label={`Screenshot of ${title(shot)}`}
            onClick={() => setOpen(shot)}
          >
            <Picture
              load={() => api.readScreenshot(shot.pack, shot.name)}
              of={key(shot)}
              label=""
              width={480}
            >
              Can't be shown
            </Picture>
          </button>
        ))}
      </div>
      {shots.length > limit && (
        <button className="more" onClick={() => setLimit(limit + step)}>
          Show more
        </button>
      )}
      {open && at >= 0 && (
        <div className="wide-dialog">
          <Dialog title={title(open)} closeBeside={!deleting} onClose={close}>
            <Picture
              load={() => api.readScreenshot(open.pack, open.name)}
              of={key(open)}
              label={`Screenshot of ${title(open)}`}
            >
              <p>This screenshot can't be shown.</p>
            </Picture>
            {deleting ? (
              <div className="buttons">
                <p>Move this screenshot to the Recycle Bin?</p>
                <button onClick={() => setDeleting(false)}>Cancel</button>
                <button className="danger" onClick={() => void remove(open)}>
                  Delete screenshot
                </button>
              </div>
            ) : (
              <div className="buttons">
                <button disabled={at === 0} onClick={() => setOpen(shots[at - 1])}>
                  Newer
                </button>
                <button disabled={at === shots.length - 1} onClick={() => setOpen(shots[at + 1])}>
                  Older
                </button>
                <span className="gap" />
                <button className="quiet" onClick={() => setDeleting(true)}>
                  Delete
                </button>
                <button onClick={() => void api.showScreenshot(open.pack, open.name).catch(onError)}>
                  Show file
                </button>
                {open.name.endsWith(".png") && (
                  <button onClick={() => void copy(open)}>Copy</button>
                )}
                <button onClick={() => void usePicture(open)}>Use as pack picture</button>
                <button className="primary" onClick={close}>
                  Close
                </button>
              </div>
            )}
          </Dialog>
        </div>
      )}
    </>
  );
}
