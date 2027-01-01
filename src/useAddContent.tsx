import { useEffect, useRef, useState } from "react";
import type { Notice } from "./App";
import type { Pack } from "./api";
import * as content from "./contentApi";
import { downloads, useJobs } from "./downloads/downloads";
import { isActive } from "./downloads/queue";
import { ShaderQuestion } from "./ShaderQuestion";
import { StandInQuestion } from "./StandInQuestion";
import { tryMod } from "./trying/api";

/** Where to switch something on in the game, if only the player can do that. */
const inGame: Record<content.Kind, string | null> = {
  mod: null,
  resourcepack: null,
  shader: "Switch it on in the game under Options, Video Settings, Shader Packs.",
};

interface Wanted {
  project_id: string;
  title: string;
  icon_url: string | null;
  /** Without one, Packyard picks the best version. */
  version?: string;
}

/** Adds something from Modrinth to a pack, and first asks about the mod that shaders need. */
export function useAddContent(props: {
  pack: Pack;
  kind: content.Kind;
  onChange: (pack: Pack) => void;
  onNotice: (notice: Notice) => void;
  onError: (error: unknown) => void;
}) {
  const { pack, kind, onError } = props;
  const { id } = pack;
  const jobs = useJobs();
  /** What Packyard looks up for a shader, before it can ask or add anything. */
  const [checking, setChecking] = useState<string | null>(null);
  const [asking, setAsking] = useState<{
    wanted: Wanted;
    shaderMod: content.ShaderMod;
  } | null>(null);

  /** A mod that couldn't be added for want of another, which has a community version. */
  const [offer, setOffer] = useState<{
    wanted: Wanted;
    withShaderMod: boolean;
    onTrial: boolean;
    /** The job that failed, to take out of the list if this solves it. */
    job: number;
    standIns: content.StandIns;
  } | null>(null);
  const shown = useRef(true);
  useEffect(() => {
    shown.current = true;
    return () => void (shown.current = false);
  }, []);

  /** On trial, the player is asked to keep or undo it after playing. Only for mods. */
  async function start(wanted: Wanted, onTrial = false) {
    if (kind !== "shader") return add(wanted, false, onTrial);
    setChecking(wanted.project_id);
    try {
      const shaderMod = await content.shaderMod(id);
      if (shaderMod.state === "ready") add(wanted, false);
      else setAsking({ wanted, shaderMod });
    } catch (error) {
      onError(error);
    } finally {
      setChecking(null);
    }
  }

  function add(wanted: Wanted, withShaderMod: boolean, onTrial = false) {
    const { project_id, title, version, icon_url } = wanted;
    setAsking(null);
    const job: number = downloads.run({
      label: `${onTrial ? "Trying" : "Adding"} ${title}`,
      pack,
      icon: icon_url,
      key: `add ${project_id}`,
      work: (onStep) =>
        onTrial
          ? tryMod(id, project_id, onStep)
          : content.addContent(id, kind, project_id, version ?? null, withShaderMod, onStep),
      failed: (error) => lookForStandIns({ wanted, withShaderMod, onTrial, job }, error),
      done: (result) => {
        props.onChange(result.pack);
        const also = result.also_added.length ? `, with ${result.also_added.join(" and ")}` : "";
        const text = [`Added ${title}${also}.`, ...result.notes, inGame[kind]];
        if (onTrial) text.push("Play the pack, then choose if you keep it.");
        props.onNotice({ text: text.filter(Boolean).join(" ") });
      },
    });
  }

  /** Says what went wrong, unless a community version of what is missing can help. */
  function lookForStandIns(
    failed: { wanted: Wanted; withShaderMod: boolean; onTrial: boolean; job: number },
    error: unknown,
  ) {
    const { wanted } = failed;
    if (kind !== "mod") return onError(error);
    downloads.run({
      label: "Looking for a community version",
      pack,
      icon: wanted.icon_url,
      key: `add ${wanted.project_id}`,
      check: true,
      hide: "at first",
      work: () => content.findStandIns(id, kind, wanted.project_id, String(error)),
      done: (standIns) => {
        if (standIns && shown.current) setOffer({ ...failed, standIns });
        else onError(error);
      },
      failed: () => onError(error),
    });
  }

  async function use(port: content.StandIns["ports"][number]) {
    if (!offer) return;
    const { wanted, withShaderMod, onTrial, job, standIns } = offer;
    setOffer(null);
    try {
      await content.useStandIn(id, standIns.missing.id, port.id);
    } catch (error) {
      return onError(error);
    }
    downloads.dismiss(job);
    const instead = { project_id: port.id, title: port.title, icon_url: port.icon_url };
    // What was asked for may be the very one that is missing.
    const next = standIns.missing.id === wanted.project_id ? instead : wanted;
    add(next, withShaderMod, onTrial);
  }

  /** Whether a project is being added, and the job that does it once there is one. */
  function adding(project: string) {
    const is = (job: (typeof jobs)[number]) =>
      isActive(job) && job.task.pack?.id === id && job.task.key === `add ${project}`;
    const job = jobs.find(is);
    return { busy: job !== undefined || checking === project, job };
  }

  const question = (
    <>
      {asking && (
        <ShaderQuestion
          pack={pack}
          shader={asking.wanted.title}
          shaderMod={asking.shaderMod}
          onAdd={(withShaderMod) => add(asking.wanted, withShaderMod)}
          onClose={() => setAsking(null)}
        />
      )}
      {offer && (
        <StandInQuestion
          pack={pack}
          standIns={offer.standIns}
          onUse={(port) => void use(port)}
          onClose={() => setOffer(null)}
        />
      )}
    </>
  );
  return { adding, start, question };
}
