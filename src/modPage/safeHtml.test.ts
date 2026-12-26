// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import config from "../../src-tauri/tauri.conf.json";
import { pictureAddress, pictureHosts, service, throughService, webLink } from "./pictures";
import { safeHtml } from "./safeHtml";

function show(markdown: string) {
  const box = document.createElement("div");
  box.append(safeHtml(markdown));
  return box;
}

describe("a description", () => {
  it("keeps its layout", () => {
    const box = show(
      "# Fast\n\n**Very** fast\n\n- one\n- two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n<details><summary>More</summary>Hidden</details>",
    );
    expect(box.querySelector("h1")?.textContent).toBe("Fast");
    expect(box.querySelector("strong")?.textContent).toBe("Very");
    expect(box.querySelectorAll("li")).toHaveLength(2);
    expect(box.querySelectorAll("td")).toHaveLength(2);
    expect(box.querySelector("summary")?.textContent).toBe("More");
  });

  it.each([
    "<script>window.hacked = 1</script>",
    "<img src=x onerror='window.hacked = 1'>",
    "<img src=https://cdn.modrinth.com/a.png onload='window.hacked = 1'>",
    "<svg onload='window.hacked = 1'><script>window.hacked = 1</script></svg>",
    "<math><mtext><table><mglyph><style><img src=x onerror='window.hacked = 1'></style></mglyph></table></mtext></math>",
    "<iframe src='https://evil.example/embed'></iframe>",
    "<iframe srcdoc='<script>parent.hacked = 1</script>'></iframe>",
    "<object data='https://evil.example/x'></object><embed src='https://evil.example/x'>",
    "<form action='https://evil.example/'><input name=password><button>Sign in</button></form>",
    "<style>* { display: none }</style><link rel=stylesheet href='https://evil.example/x.css'>",
    "<meta http-equiv=refresh content='0;url=https://evil.example/'><base href='https://evil.example/'>",
    "<div style='position:fixed;inset:0' class=notice id=root onclick='window.hacked = 1' data-link='x'>Click</div>",
    "[x](javascript:window.hacked=1) <a href=' java\nscript:window.hacked=1'>y</a>",
    "<a href='data:text/html,<script>1</script>' target=_blank ping='https://evil.example/'>z</a>",
  ])("can't do anything with %s", (text) => {
    const box = show(text);
    document.body.replaceChildren(box);
    expect("hacked" in window).toBe(false);
    const allowed = "alt title width height src loading data-source role tabindex data-link data-anchor".split(" ");
    for (const element of box.querySelectorAll("*")) {
      expect(
        "script style svg math iframe object embed form input button link meta base".split(" "),
      ).not.toContain(element.localName);
      for (const { name, value } of element.attributes) {
        expect(allowed).toContain(name);
        if (name === "data-link") expect(value).toMatch(/^https?:/);
        if (name === "src") {
          expect([...pictureHosts, service]).toContain(new URL(value).host);
        }
      }
    }
  });

  it("never has an address that the app itself would open", () => {
    const box = show("[Wiki](https://example.com/wiki) and [Sodium](/mod/sodium) and [up](#top)");
    const links = [...box.querySelectorAll("a")];
    expect(links.every((a) => !a.hasAttribute("href"))).toBe(true);
    expect(links.map((a) => a.dataset.link)).toEqual([
      "https://example.com/wiki",
      "https://modrinth.com/mod/sodium",
      undefined,
    ]);
    expect(links[2].dataset.anchor).toBe("top");
  });

  it("shows pictures from any site, through the image service where needed", () => {
    const ours = "https://cdn.modrinth.com/data/a.png";
    const theirs = "https://example.com/b.png?x=1&y=2";
    const box = show(
      `![A](${ours})\n\n[![B](${theirs})](https://example.com/)\n\n![C](file:///c.png)`,
    );
    const images = [...box.querySelectorAll("img")];
    expect(images.map((i) => i.src)).toEqual([ours, throughService(theirs)]);
    expect(images.every((i) => i.getAttribute("loading") === "lazy")).toBe(true);
    expect(images[1].dataset.source).toBe(theirs);
    expect(images[1].closest("a")?.dataset.link).toBe("https://example.com/");
    expect(box.textContent).toContain("C");
  });

  it("links to videos", () => {
    const box = show('<iframe src="https://www.youtube.com/embed/abc-123?x=1"></iframe>');
    const a = box.querySelector("a.video");
    expect(a?.getAttribute("data-link")).toBe("https://www.youtube.com/watch?v=abc-123");
    expect(a?.querySelector("img")?.dataset.source).toContain("/vi/abc-123/");
  });
});

it("tells websites and pictures from other addresses", () => {
  expect(webLink("file:///C:/Windows")).toBeNull();
  expect(webLink("steam://run/1")).toBeNull();
  expect(webLink("http://")).toBeNull();
  for (const address of [
    "https://cdn.modrinth.com.evil.example/a.png",
    "https://cdn.modrinth.com@evil.example/a.png",
    "https://cdn.modrinth.com:81/a.png",
    "http://cdn.modrinth.com/a.png",
  ]) {
    expect(pictureAddress(address)).toBe(throughService(webLink(address)!));
  }
  expect(pictureAddress("data:image/svg+xml,x")).toBeNull();
});

it("has the same picture sites as the security policy", () => {
  const policy = config.app.security.csp.match(/img-src ([^;]+)/)![1];
  const hosts = [...pictureHosts, service].map((host) => `https://${host}`);
  // The news shows Mojang's pictures, which descriptions can't.
  const news = "https://launchercontent.mojang.com";
  expect(policy.split(" ")).toEqual(["'self'", "data:", ...hosts, news]);
});
