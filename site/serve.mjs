// out/ served as GitHub Pages serves it, under /whirl/, for the browser tests. No packages.
// Only files that were there at the start are read, from a table: no request text reaches a path.
import { readFileSync, readdirSync } from "node:fs";
import { createServer } from "node:http";
import { join, relative, sep } from "node:path";

const types = { wasm: "application/wasm", ttf: "font/ttf", woff2: "font/woff2", webp: "image/webp", html: "text/html; charset=utf-8", js: "text/javascript", svg: "image/svg+xml", png: "image/png", txt: "text/plain", xml: "text/xml" };

// dir is the folder that holds out/. Gives the server, to close, and the site's address.
export async function serve(dir) {
  const out = dir + "out/";
  const files = new Map(
    readdirSync(out, { recursive: true, withFileTypes: true })
      .filter((entry) => entry.isFile())
      .map((entry) => join(entry.parentPath, entry.name))
      .map((file) => [relative(out, file).split(sep).join("/"), file]),
  );
  const server = createServer((req, res) => {
    const url = req.url.split("?")[0];
    if (!url.startsWith("/whirl/")) return res.writeHead(404).end();
    const path = url.slice(7);
    const found = files.get(path === "" || path.endsWith("/") ? path + "index.html" : path);
    const file = found ?? files.get("404.html");
    res.writeHead(found ? 200 : 404, { "content-type": types[file.split(".").pop()] ?? "application/octet-stream" });
    res.end(readFileSync(file));
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  return { server, site: `http://127.0.0.1:${server.address().port}/whirl/` };
}
